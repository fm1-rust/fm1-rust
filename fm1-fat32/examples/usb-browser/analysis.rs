//! Summarize one rekordbox analysis file in a single pass. A PWAV overview
//! covers the whole track but has no time scale. The PQTZ beat strip and
//! PWV3 detail share the same window of 216 pixels at 30 pixels per second.
//!
//! See the [ANLZ beat grid and waveform sections](https://djl-analysis.deepsymmetry.org/rekordbox-export-analysis/anlz.html).

use fm1_fat32::{BlockDevice, Error, File, Volume};
use wavegraph_rbox::anlz::{self, Event};

const WIDTH: usize = 216;

#[derive(Debug)]
pub(super) struct Analysis {
    pub heights: [u8; WIDTH],
    pub ticks: [u8; WIDTH],
    pub tempo: Option<u16>,
    pub beats: u32,
    pub preview: bool,
    pub detail: bool,
}

/// Rewind after the browser's header check. Publish the display only if
/// the parser validates the entire declared ANLZ extent.
#[allow(
    clippy::arithmetic_side_effects,
    reason = "The checked pixel lookups stop preview at 400 and detail at 1080. Even 400 x WIDTH fits in 32 bits."
)]
pub(super) async fn read<D: BlockDevice>(
    volume: &mut Volume<D>,
    file: &mut File,
) -> Result<Analysis, anlz::Error<Error<D::Error>>> {
    volume.seek(file, 0).await.map_err(anlz::Error::Read)?;
    let mut view = Analysis {
        heights: [0; WIDTH],
        ticks: [0; WIDTH],
        tempo: None,
        beats: 0,
        preview: false,
        detail: false,
    };
    let mut correction = 0;
    let mut detail = 0;
    let mut preview = 0;
    anlz::read(
        &mut [0; 512],
        async |dst| volume.read_file(file, dst).await,
        |event| match event {
            Event::BeatGrid { flags, .. } => {
                // The signed low word corrects each beat's stored time in ms.
                let [_, _, hi, lo] = flags.to_be_bytes();
                correction = i32::from(i16::from_be_bytes([hi, lo]));
            }
            Event::Beat {
                beat_in_bar,
                tempo_centi_bpm,
                time_ms,
            } => {
                view.beats = view.beats.saturating_add(1);
                if tempo_centi_bpm != 0 {
                    view.tempo.get_or_insert(tempo_centi_bpm);
                }

                // Pixel x spans [x/30, (x+1)/30) seconds. Ignore beats outside
                // the window and preserve the downbeat when two marks collide.
                if let Some(ms) = time_ms.checked_add_signed(correction)
                    && let Ok(x) = usize::try_from(ms.saturating_mul(30) / 1000)
                    && let Some(mark) = view.ticks.get_mut(x)
                {
                    *mark = (*mark).max(if beat_in_bar == 1 { 2 } else { 1 });
                }
            }
            Event::Preview(bytes) if !bytes.is_empty() && !view.detail => {
                // Project the standard 400 PWAV columns onto the display.
                // Keep each pixel's peak, excluding the upper brightness bits.
                view.preview = true;
                for byte in bytes {
                    let Some(peak) = view.heights.get_mut(preview * WIDTH / 400) else {
                        break;
                    };
                    *peak = (*peak).max(byte & 31);
                    preview += 1;
                }
            }
            Event::Detail(bytes) if !bytes.is_empty() => {
                // PWV3 supplies 150 columns per second, so five input columns
                // cover each pixel. Prefer this timed waveform over a preview.
                if !view.detail {
                    view.detail = true;
                    view.preview = false;
                    view.heights.fill(0);
                }
                for byte in bytes {
                    let Some(peak) = view.heights.get_mut(detail / 5) else {
                        break;
                    };
                    *peak = (*peak).max(byte & 31);
                    detail += 1;
                }
            }
            _ => {}
        },
    )
    .await?;
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::{
        convert::Infallible,
        pin::pin,
        task::{Context, Poll, Waker},
    };
    use sdmmc_async::testing::{FileSpec, RamCard, fat32_image};
    use std::io::Read;
    use wavegraph_rbox::anlz::Section;

    fn from_card(
        detail: &[u8],
        omit_tail: usize,
    ) -> Result<Analysis, anlz::Error<Error<Infallible>>> {
        let run = async {
            let beats = [
                anlz::beat_bytes(1, 12_840, 10),
                anlz::beat_bytes(2, 12_850, 510),
                anlz::beat_bytes(3, 12_860, 7210),
            ];
            let mut overview = [0_u8; 400];
            overview[399] = 0xfa;
            let mut payload = [beats.as_flattened(), &overview, detail];
            let mut bytes = Vec::new();
            anlz::write(
                &mut [0; 64],
                &[
                    Section::BeatGrid {
                        flags: 0x0008_fff6,
                        count: 3,
                    },
                    Section::Preview(400),
                    Section::Detail(u32::try_from(detail.len()).expect("test data fits")),
                ],
                async |i, dst| payload[i].read(dst),
                async |src| {
                    bytes.extend_from_slice(src);
                    Ok(src.len())
                },
            )
            .await
            .expect("encode ANLZ");
            bytes.truncate(bytes.len().saturating_sub(omit_tail));
            let image = fat32_image(
                true,
                &[FileSpec {
                    name: "ANLZ0000.DAT",
                    short: "ANLZ0000DAT",
                    long: false,
                    data: &bytes,
                }],
            );
            let mut volume = Volume::mount(RamCard::new(image)).await.expect("mount");
            let mut file = volume.open_file("ANLZ0000.DAT").await.expect("open");
            volume.seek(&mut file, 4).await.expect("skip magic");
            read(&mut volume, &mut file).await
        };
        let Poll::Ready(view) = pin!(run).poll(&mut Context::from_waker(Waker::noop())) else {
            unreachable!("RAM image transfers complete synchronously")
        };
        view
    }

    #[test]
    fn truncated_detail_invalidates_the_earlier_preview_and_grid() {
        assert!(matches!(
            from_card(&[31; 1024], 1),
            Err(anlz::Error::UnexpectedEof)
        ));
    }

    #[test]
    fn preview_and_corrected_grid_use_separate_scales() {
        let view = from_card(&[], 0).expect("read ANLZ");
        assert!(view.preview && !view.detail);
        assert_eq!(view.heights[215], 26);
        assert_eq!(view.tempo, Some(12_840));
        assert_eq!(view.beats, 3);
        assert_eq!(view.ticks[0], 2);
        assert_eq!(view.ticks[15], 1);
        assert_eq!(view.ticks.iter().filter(|&&n| n != 0).count(), 2);
    }

    #[test]
    fn detail_replaces_preview_and_keeps_peaks_across_sectors() {
        let mut detail = [0; 1081];
        detail[79] = 0xf3;
        // PWV3 begins at file offset 520, so pixel 100 straddles byte 1024.
        detail[503] = 0x1c;
        detail[504] = 0x08;
        detail[1080] = 31;
        let view = from_card(&detail, 0).expect("read ANLZ");
        assert!(view.detail && !view.preview);
        assert_eq!(view.heights[15], 19);
        assert_eq!(view.heights[100], 28);
        assert_eq!(view.heights[215], 0);
    }
}
