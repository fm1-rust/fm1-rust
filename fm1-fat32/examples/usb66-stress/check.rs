//! Host-testable checks for the endpoint switching experiment.
#![forbid(unsafe_code)]
#[cfg(test)]
use core::{
    pin::Pin,
    task::{Context, Poll, Waker},
};
#[cfg(test)]
use fm1::time::Timers;
use fm1::usb_host::{BulkInStats, CommandSample};

pub(crate) type Group = [[u8; 512]; 8];
pub(crate) const N: usize = 8;
pub(crate) const SEARCH: u32 = 256;
#[cfg(any(test, not(feature = "usb-queue")))]
pub(crate) const TRIALS: u32 = 512;

#[cfg(any(test, not(feature = "usb-queue")))]
pub(crate) fn cut(i: u32) -> u32 {
    if i < 244 { 1 } else { i.wrapping_sub(244) % 67 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Difference {
    pub offset: usize,
    pub expected: u8,
    pub got: u8,
}

pub(crate) fn compare(reference: &Group, data: &Group) -> Result<(), Difference> {
    unchanged(reference, data, 0)
}

// Every packet must differ from every other packet, even across the
// 2 KiB boundary. This also rejects all-zero and repeating sectors.
pub(crate) fn distinct(data: &Group) -> bool {
    let (packets, _) = data.as_flattened().as_chunks::<64>();
    packets
        .iter()
        .enumerate()
        .all(|(i, p)| !packets[..i].contains(p))
}

// Search both the beginning of a partially used drive and distant LBAs.
// Reject duplicate selections and repeated payloads separately.
pub(crate) fn candidate(blocks: u32, i: u32) -> Option<u32> {
    let groups = blocks / 8;
    if groups == 0 || i >= SEARCH {
        return None;
    }
    let k = i / 2;
    let g = if i.is_multiple_of(2) {
        // First 128 MiB in 1 MiB steps, wrapping on smaller media.
        k.checked_mul(256)?.checked_rem(groups)?
    } else {
        // Permute all 128 bins. The product fits in u64.
        let bin = k.checked_mul(73)?.checked_add(49)? % 128;
        u32::try_from(u64::from(bin).checked_mul(u64::from(groups))? / 128).ok()?
    };
    g.checked_mul(8)
}

pub(crate) fn slot(i: u32) -> usize {
    // Use the same non-sequential order in both modes.
    [0, 7, 1, 6, 2, 5, 3, 4][usize::from(i.to_le_bytes()[0] & 7)]
}

// Same bounded coalescing and task-waker handoff as DJFM. No timer
// polling inside the batch. Completion can race either poll.
#[cfg(test)]
pub(crate) fn poll_read<F: Future>(
    mut read: Pin<&mut F>,
    cx: &mut Context<'_>,
    mut armed: impl FnMut() -> bool,
    mut cycles: impl FnMut() -> u32,
) -> Poll<F::Output> {
    let start = cycles();
    let mut local = Context::from_waker(Waker::noop());
    for _ in 0..256 {
        if let Poll::Ready(value) = read.as_mut().poll(&mut local) {
            return Poll::Ready(value);
        }
        if armed() {
            return read.poll(cx);
        }
        if cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ / 4_000 {
            break;
        }
    }
    cx.waker().wake_by_ref();
    Poll::Pending
}

pub(crate) fn unchanged(expected: &Group, data: &Group, mask: u8) -> Result<(), Difference> {
    for (offset, (&x, &got)) in expected
        .as_flattened()
        .iter()
        .zip(data.as_flattened())
        .enumerate()
    {
        let expected = x ^ mask;
        if expected != got {
            return Err(Difference {
                offset,
                expected,
                got,
            });
        }
    }
    Ok(())
}

// Packets actually retired, including the command and status wrappers.

pub(crate) fn prefix(c: CommandSample) -> Option<u32> {
    if c.bytes > 4096
        || !c.bytes.is_multiple_of(64)
        || (!c.sent && c.bytes != 0)
        || (c.received && c.bytes != 4096)
    {
        return None;
    }
    u32::from(c.sent)
        .checked_add(u32::try_from(c.bytes / 64).ok()?)?
        .checked_add(u32::from(c.received))
}
pub(crate) fn payload_assists(pre: BulkInStats, post: BulkInStats, expected: u32) -> Option<u32> {
    let missed = post.assisted_packets.checked_sub(pre.assisted_packets)?;
    let delivered = post.irq_packets.checked_sub(pre.irq_packets)?;
    (delivered.checked_add(missed)? == expected).then_some(missed)
}
#[cfg(test)]
pub(crate) fn autonomous(
    start: CommandSample,
    end: CommandSample,
    pre: BulkInStats,
    post: BulkInStats,
) -> bool {
    start.tag == end.tag
        // The CBW can already have retired during the single launching
        // poll. The no-repoll caller and the independent counter delta
        // establish autonomy even when the first sample was late.
        && prefix(start).is_some_and(|n| n < 66)
        && prefix(end) == Some(66)
        && end.assisted == 0
        && payload_assists(pre, post, 64) == Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::future::pending;
    #[test]
    fn schedule_has_positive_controls_and_all_cuts() {
        let mut counts = [0u32; 67];
        for i in 0..TRIALS {
            counts[cut(i) as usize] += 1;
            assert_ne!(slot(i), slot(i + 1));
        }
        assert_eq!(counts[1], 248);
        assert!(counts.into_iter().all(|x| x >= 4));
    }
    #[test]
    fn every_retired_prefix_is_distinct() {
        for n in 0..=66u32 {
            let c = CommandSample {
                sent: n > 0,
                received: n == 66,
                bytes: (n.saturating_sub(1).min(64) as usize) * 64,
                ..Default::default()
            };
            assert_eq!(prefix(c), Some(n));
        }
        for c in [
            CommandSample {
                bytes: 1,
                ..Default::default()
            },
            CommandSample {
                received: true,
                ..Default::default()
            },
            CommandSample {
                bytes: 64,
                ..Default::default()
            },
        ] {
            assert!(prefix(c).is_none());
        }
        assert_eq!(cut(TRIALS - 1), 66);
    }
    #[test]
    fn no_credit_for_midpoint_drop_watchdog_or_reused_completion() {
        let start = CommandSample {
            tag: 3,
            ..Default::default()
        };
        let end = CommandSample {
            sent: true,
            bytes: 4096,
            received: true,
            ..start
        };
        let pre = BulkInStats::default();
        let post = BulkInStats {
            irq_packets: 64,
            ..pre
        };
        assert!(autonomous(start, end, pre, post));
        for bad in [
            CommandSample { bytes: 2048, ..end },
            CommandSample { tag: 2, ..end },
            CommandSample { assisted: 1, ..end },
            CommandSample { assisted: 2, ..end },
            CommandSample {
                received: false,
                ..end
            },
        ] {
            assert!(!autonomous(start, bad, pre, post));
        }
        assert!(!autonomous(
            start,
            end,
            pre,
            BulkInStats {
                irq_packets: 63,
                assisted_packets: 1
            }
        ));
        assert!(!autonomous(end, end, pre, post));
    }
    #[test]
    fn drive_selection_and_corruption() {
        let mut a = [[0; 512]; 8];
        assert!(!distinct(&a));
        for (i, chunk) in (0u8..).zip(a.as_flattened_mut().as_chunks_mut::<64>().0) {
            chunk.fill(i);
        }
        assert!(distinct(&a));
        for offset in [0, 2047, 2048, 4095] {
            let mut b = a;
            b.as_flattened_mut()[offset] ^= 1;
            assert_eq!(compare(&a, &b).expect_err("changed").offset, offset);
        }
        assert_eq!(candidate(7, 0), None);
        for i in 0..SEARCH {
            assert!(candidate(u32::MAX, i).expect("lba") <= u32::MAX - 8);
        }
        for n in 0..TRIALS {
            assert!(slot(n) < N);
        }
    }
    #[test]
    fn bounded_poll_waits_only_for_hardware_or_budget() {
        for armed in [true, false] {
            let mut count = 0;
            let mut read = core::pin::pin!(pending::<()>());
            assert!(
                poll_read(
                    read.as_mut(),
                    &mut Context::from_waker(Waker::noop()),
                    || {
                        count += 1;
                        armed
                    },
                    || 0
                )
                .is_pending()
            );
            assert_eq!(count, if armed { 1 } else { 256 });
        }
    }
}
