//! Keep one page of names and one directory bookmark per parent folder.
use fm1_fat32::{BlockDevice, Directory, Error, File, Name, Volume};
use heapless::{String, Vec};

const ROWS: usize = 6;

#[derive(Clone, Copy)]
struct Position {
    page: Directory,
    offset: usize,
    row: usize,
}

pub(super) struct Row {
    pub name: Name,
    pub folder: bool,
}

pub(super) struct List {
    pub path: String<1024>,
    pub rows: Vec<Row, ROWS>,
    position: Position,
    next: Option<Directory>,
    parents: Vec<Position, 24>,
}

impl List {
    pub fn root(page: Directory) -> Self {
        Self {
            path: String::new(),
            rows: Vec::new(),
            position: Position {
                page,
                offset: 0,
                row: 0,
            },
            next: None,
            parents: Vec::new(),
        }
    }

    pub fn selected(&self) -> usize {
        self.position.row
    }

    pub fn number(&self) -> usize {
        self.position
            .offset
            .saturating_add(self.selected())
            .saturating_add(1)
    }

    pub async fn load<D: BlockDevice>(
        &mut self,
        volume: &mut Volume<D>,
    ) -> Result<(), Error<D::Error>> {
        self.rows.clear();
        self.next = None;
        let mut dir = self.position.page;
        while let Some(entry) = volume.next_entry(&mut dir).await? {
            let _ = self.rows.push(Row {
                name: entry.name,
                folder: entry.is_directory,
            });
            if self.rows.is_full() {
                // Peek on a copy. Turning past the last entry must not open a blank page.
                let mut lookahead = dir;
                if volume.next_entry(&mut lookahead).await?.is_some() {
                    self.next = Some(dir);
                }
                break;
            }
        }
        self.position.row = self.position.row.min(self.rows.len().saturating_sub(1));
        Ok(())
    }

    pub async fn turn<D: BlockDevice>(
        &mut self,
        volume: &mut Volume<D>,
        delta: i8,
    ) -> Result<(), Error<D::Error>> {
        for _ in 0..delta.unsigned_abs() {
            if delta > 0 && self.selected().saturating_add(1) >= self.rows.len() {
                let Some(page) = self.next else { break };
                self.position = Position {
                    page,
                    offset: self.position.offset.saturating_add(ROWS),
                    row: 0,
                };
                self.load(volume).await?;
            } else if delta < 0 && self.selected() == 0 {
                if self.position.offset == 0 {
                    break;
                }
                // FAT directories only advance. Replay to the previous page when
                // moving backwards instead of keeping a growing index in SRAM.
                let offset = self.position.offset.saturating_sub(ROWS);
                let mut page = volume.open_dir(&self.path).await?;
                for _ in 0..offset {
                    volume
                        .next_entry(&mut page)
                        .await?
                        .ok_or(Error::InvalidCluster)?;
                }
                self.position = Position {
                    page,
                    offset,
                    row: ROWS - 1,
                };
                self.load(volume).await?;
            } else {
                self.position.row = self
                    .selected()
                    .saturating_add_signed(isize::from(delta.signum()));
            }
        }
        Ok(())
    }

    pub async fn open<D: BlockDevice>(
        &mut self,
        volume: &mut Volume<D>,
    ) -> Result<Option<File>, Error<D::Error>> {
        let Some(row) = self.rows.get(self.selected()) else {
            return Ok(None);
        };
        let name = row.name.as_str();
        let end = self.path.len();
        if name.contains('/') || matches!(name, "" | "." | "..") {
            return Err(Error::InvalidName);
        }
        if self.path.capacity().saturating_sub(end) <= name.len()
            || (row.folder && self.parents.is_full())
        {
            return Err(Error::NameTooLong);
        }
        let _ = self.path.push('/');
        let _ = self.path.push_str(name);
        if !row.folder {
            let result = volume.open_file(&self.path).await;
            self.path.truncate(end);
            return result.map(Some);
        }
        let page = match volume.open_dir(&self.path).await {
            Ok(dir) => dir,
            Err(e) => {
                self.path.truncate(end);
                return Err(e);
            }
        };
        let _ = self.parents.push(self.position);
        self.position = Position {
            page,
            offset: 0,
            row: 0,
        };
        self.load(volume).await?;
        Ok(None)
    }

    pub async fn back<D: BlockDevice>(
        &mut self,
        volume: &mut Volume<D>,
    ) -> Result<(), Error<D::Error>> {
        if let Some(parent) = self.parents.pop() {
            self.path.truncate(self.path.rfind('/').unwrap_or(0));
            self.position = parent;
            self.load(volume).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::task::{Context, Poll, Waker};
    use sdmmc_async::testing::{FileSpec, RamCard, fat32_image};

    const TITLE: &str = "Café after midnight.wav";

    fn run(task: impl Future<Output = ()>) {
        let mut cx = Context::from_waker(Waker::noop());
        assert_eq!(core::pin::pin!(task).poll(&mut cx), Poll::Ready(()));
    }

    async fn tracks(count: usize) -> (Volume<RamCard>, List) {
        let mut entries = [
            "A       MP3",
            "B       MP3",
            "C       MP3",
            "D       MP3",
            "E       MP3",
            "F       MP3",
            "CAFEAF~1WAV",
        ]
        .map(|short| FileSpec {
            name: "",
            short,
            long: false,
            data: short.as_bytes(),
        });
        entries[6].name = TITLE;
        entries[6].long = true;
        entries[6].data = b"MIX";
        let mut volume = Volume::mount(RamCard::new(fat32_image(true, &entries[..count])))
            .await
            .expect("mount");
        let mut list = List::root(volume.open_root());
        list.load(&mut volume).await.expect("first page");
        (volume, list)
    }

    #[test]
    fn empty_directory_has_no_selection_to_open() {
        run(async {
            let (mut volume, mut list) = tracks(0).await;
            for delta in [1, -1] {
                list.turn(&mut volume, delta).await.expect("turn");
                assert!(list.rows.is_empty());
                assert!(list.open(&mut volume).await.expect("empty").is_none());
                assert!(list.path.is_empty());
            }
        });
    }

    #[test]
    fn full_last_page_has_no_blank_successor() {
        run(async {
            let (mut volume, mut list) = tracks(ROWS).await;
            list.turn(&mut volume, i8::MAX).await.expect("end");
            assert_eq!(list.number(), ROWS);
            assert_eq!(list.rows[list.selected()].name.as_str(), "F.MP3");
            list.turn(&mut volume, i8::MIN).await.expect("start");
            assert_eq!(list.number(), 1);
        });
    }

    #[test]
    fn path_limit_counts_separator_and_utf8_bytes_without_losing_selection() {
        run(async {
            let (mut volume, mut list) = tracks(7).await;
            list.turn(&mut volume, 6).await.expect("second page");
            // Five 200-byte components leave room for the 24-byte title alone.
            let prefix = format!("/{}", "x".repeat(199)).repeat(5);
            list.path.push_str(&prefix).expect("parent path");
            assert!(matches!(
                list.open(&mut volume).await,
                Err(Error::NameTooLong)
            ));
            assert_eq!(list.path.as_str(), prefix.as_str());
            assert_eq!(list.number(), 7);
            assert_eq!(list.rows[list.selected()].name.as_str(), TITLE);
        });
    }

    #[test]
    fn back_restores_parent_path_and_selection() {
        run(async {
            // The fixture builder accepts files only. Put one empty file in
            // the child's first sector, then give its parent the directory bit.
            let mut child = [0; 512];
            child[..11].copy_from_slice(b"TRACK   WAV");
            child[11] = 0x20;
            let entries = [
                FileSpec {
                    name: "",
                    short: "ONE     WAV",
                    long: false,
                    data: &[],
                },
                FileSpec {
                    name: "",
                    short: "MUSIC      ",
                    long: false,
                    data: &child,
                },
            ];
            let mut image = fat32_image(false, &entries);
            let entry = image
                .as_chunks_mut::<32>()
                .0
                .iter_mut()
                .find(|entry| &entry[..11] == b"MUSIC      ")
                .expect("MUSIC");
            entry[11] = 0x10;
            entry[28..].fill(0);
            let mut volume = Volume::mount(RamCard::new(image)).await.expect("mount");
            let mut list = List::root(volume.open_root());
            list.load(&mut volume).await.expect("first page");
            list.turn(&mut volume, 1).await.expect("next");
            assert!(list.open(&mut volume).await.expect("folder").is_none());
            assert_eq!(list.path, "/MUSIC");
            assert_eq!(list.rows[0].name.as_str(), "TRACK.WAV");
            assert!(list.open(&mut volume).await.expect("child").is_some());
            list.back(&mut volume).await.expect("back");
            assert!(list.path.is_empty());
            assert_eq!(list.selected(), 1);
        });
    }

    #[test]
    fn navigate_pages_and_open_from_the_current_row() {
        run(async {
            let (mut volume, mut list) = tracks(7).await;
            list.turn(&mut volume, 8).await.expect("next");
            assert_eq!(list.number(), 7);
            assert_eq!(list.rows[list.selected()].name.as_str(), TITLE);
            let mut track = list.open(&mut volume).await.expect("read").expect("file");
            let mut title = [0; 3];
            assert_eq!(volume.read_file(&mut track, &mut title).await, Ok(3));
            assert_eq!(&title, b"MIX");
            list.turn(&mut volume, -1).await.expect("previous");
            assert_eq!(list.number(), 6);
            assert_eq!(list.rows[list.selected()].name.as_str(), "F.MP3");
            list.back(&mut volume).await.expect("stay at root");
            assert!(list.path.is_empty());
            assert!(!list.rows[list.selected()].folder);
        });
    }
}
