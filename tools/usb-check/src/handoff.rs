//! Pass the most recent USB host report across the mandatory role reset.
//! This image shares the stack survey's retained SRAM convention. Only
//! plain text is stored. No pointer, USB handle, or write authorization
//! can be restored. A missing or interrupted record selects the menu.

use heapless::String;

pub(super) type Log = String<2048>;
const TAG: u32 = u32::from_le_bytes(*b"ULG1");
const HEADER: usize = 3;
const WORDS: usize = HEADER + 2048 / 4;
const DISK: u32 = 1 << 31;

// The first line fits the existing fm1 log SysEx response. All remaining
// lines are available on the diagnostic's read-only USB disk.
fn valid(log: &str) -> bool {
    log.starts_with("HOST ")
        && log.ends_with('\n')
        && log
            .lines()
            .next()
            .is_some_and(|line| line.len() <= fm1::usb_midi::UsbLog::MAX_LINE_LEN)
        && log.bytes().all(|b| matches!(b, b' '..=b'~' | b'\n'))
}

// Check the format word (length and disk shortcut) as well as the text.
// FNV-1a detects accidental corruption across reset. It is not authentication.
fn check(format: u32, bytes: &[u8]) -> u32 {
    format
        .to_le_bytes()
        .iter()
        .chain(bytes)
        .fold(0x811c9dc5_u32, |h, b| {
            (h ^ u32::from(*b)).wrapping_mul(0x01000193)
        })
}

trait Words {
    fn get(&self, index: usize) -> u32;
    fn set(&mut self, index: usize, value: u32);
    fn sync(&self);
}

fn publish(mem: &mut impl Words, log: &Log, disk: bool) {
    mem.set(0, 0);
    mem.sync();
    if !valid(log) {
        return;
    }
    let format = log.len() as u32 | if disk { DISK } else { 0 };
    mem.set(1, format);
    mem.set(2, check(format, log.as_bytes()));
    for (i, bytes) in log.as_bytes().chunks(4).enumerate() {
        let mut word = [0; 4];
        word[..bytes.len()].copy_from_slice(bytes);
        mem.set(HEADER + i, u32::from_le_bytes(word));
    }
    // Only a complete text and header may become visible to the next boot.
    mem.sync();
    mem.set(0, TAG);
    mem.sync();
}

fn take(mem: &mut impl Words) -> Option<(Log, bool)> {
    if mem.get(0) != TAG {
        return None;
    }
    // One boot consumes the shortcut even if validation fails.
    mem.set(0, 0);
    mem.sync();
    let format = mem.get(1);
    let len = (format & !DISK) as usize;
    let mut text = Log::new();
    if len > text.capacity() {
        return None;
    }
    for i in 0..len.div_ceil(4) {
        let word = mem.get(HEADER + i).to_le_bytes();
        let n = (len - text.len()).min(4);
        text.push_str(core::str::from_utf8(&word[..n]).ok()?).ok()?;
    }
    if !valid(&text) || mem.get(2) != check(format, text.as_bytes()) {
        return None;
    }
    Some((text, format & DISK != 0))
}

// The hardware handle stays local to the CPU0 entry point.
pub(super) struct Handoff {
    #[cfg(target_os = "none")]
    local: core::marker::PhantomData<*mut ()>,
    #[cfg(not(target_os = "none"))]
    image: [u32; WORDS],
}

impl Handoff {
    /// # Safety
    /// On target, claim exactly once on CPU0. The qualified loader must
    /// leave 0x01c7c000..0x01c7c80c as readable, writable retained SRAM
    /// with defined (possibly arbitrary) word contents. Keep CPU1, IRQs,
    /// and DMA out of this range for this image's entire execution.
    pub(super) unsafe fn claim() -> Self {
        Self {
            #[cfg(target_os = "none")]
            local: core::marker::PhantomData,
            #[cfg(not(target_os = "none"))]
            image: [0; WORDS],
        }
    }

    pub(super) fn save(&mut self, log: &Log, disk: bool) {
        publish(self, log, disk);
    }

    pub(super) fn checkpoint(&mut self, message: &str) {
        self.save(&Log::try_from(message).expect("short stage name"), false);
    }

    pub(super) fn clear(&mut self) {
        self.set(0, 0);
        self.sync();
    }

    pub(super) fn load(&mut self) -> Option<(Log, bool)> {
        take(self)
    }
}

#[cfg(target_os = "none")]
impl Handoff {
    fn address(index: usize) -> usize {
        const START: usize = 0x01c7_c000;
        const _: () = assert!(START + 4 * WORDS == 0x01c7_c80c);
        assert!(index < WORDS);
        START + index * 4
    }
}

#[cfg(target_os = "none")]
impl Words for Handoff {
    fn get(&self, index: usize) -> u32 {
        // SAFETY: address checks the entire aligned word lies in the
        // range reserved by claim, outside Rust allocations. Its physical
        // contents are initialized by hardware and every u32 is valid.
        // This CPU is the only accessor and creates no RAM references.
        unsafe { core::ptr::without_provenance::<u32>(Self::address(index)).read_volatile() }
    }

    fn set(&mut self, index: usize, value: u32) {
        // SAFETY: the checked aligned word is in the same exclusively
        // owned writable range. No Rust allocation or DMA target overlaps
        // it. IRQ handlers never access this range.
        unsafe {
            core::ptr::without_provenance_mut::<u32>(Self::address(index)).write_volatile(value)
        }
    }

    fn sync(&self) {
        // SAFETY: fm1's shim.S provides this no-argument C ABI function.
        // It issues CSYNC and returns, with no caller preconditions.
        unsafe extern "C" {
            safe fn fm1_csync();
        }
        fm1_csync();
    }
}

#[cfg(not(target_os = "none"))]
impl Words for Handoff {
    fn get(&self, i: usize) -> u32 {
        self.image[i]
    }
    fn set(&mut self, i: usize, v: u32) {
        self.image[i] = v;
    }
    fn sync(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Handoff {
        Handoff { image: [0; WORDS] }
    }

    #[test]
    fn a_reset_during_publication_never_selects_a_partial_report() {
        struct Cut {
            mem: Handoff,
            remaining: usize,
        }
        impl Words for Cut {
            fn get(&self, index: usize) -> u32 {
                self.mem.get(index)
            }

            fn set(&mut self, index: usize, value: u32) {
                if self.remaining > 0 {
                    self.remaining -= 1;
                    self.mem.set(index, value);
                }
            }

            fn sync(&self) {}
        }
        let log = Log::try_from("HOST Write failed\nphase=CSW\n").unwrap();
        // Clear tag, format, checksum, payload, and the final commit tag.
        let writes = HEADER + log.len().div_ceil(4) + 1;
        for remaining in 0..=writes {
            let mut cut = Cut {
                mem: blank(),
                remaining,
            };
            publish(&mut cut, &log, true);
            assert_eq!(
                cut.mem.load(),
                (remaining == writes).then(|| (log.clone(), true))
            );
        }
    }

    #[test]
    fn only_complete_one_shot_reports_can_request_the_read_only_disk() {
        let mut log = Log::try_from("HOST Write failed\n").unwrap();
        while log.len() < log.capacity() - 1 {
            log.push('x').unwrap();
        }
        log.push('\n').unwrap();
        for disk in [true, false] {
            let mut mem = blank();
            mem.save(&log, disk);
            let image = mem.image;
            assert_eq!(mem.load(), Some((log.clone(), disk)));
            assert_eq!(mem.load(), None);
            for word in 0..WORDS {
                mem.image = image;
                mem.image[word] ^= 1;
                assert!(mem.load().is_none());
            }
            mem.image = image;
            mem.image[1] ^= DISK;
            assert!(mem.load().is_none());
            mem.image = image;
            mem.image[1] = u32::MAX;
            assert!(mem.load().is_none());
        }
    }

    #[test]
    fn partial_last_words_and_nonprintable_data() {
        for extra in ["", "x", "xx", "xxx"] {
            let mut log = Log::try_from("HOST OK\n").unwrap();
            log.push_str(extra).unwrap();
            log.push('\n').unwrap();
            let mut mem = blank();
            mem.save(&log, false);
            assert_eq!(mem.load(), Some((log, false)));
            mem.save(&Log::try_from("HOST \x1b[2J\n").unwrap(), true);
            assert!(mem.load().is_none());
        }
    }
}
