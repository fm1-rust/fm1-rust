//! USB66Q retains USB66F's two guarded scratch pages. One is now a real
//! move-only cache victim. The other checks exact and stale promotions.
#![forbid(unsafe_code)]
use super::*;
use fm1::usb_host::CachePage;
use static_cell::ConstStaticCell;

const HELD: u32 = 128;
const LATE: u32 = 64;
pub(super) const TRIALS: u32 = HELD + LATE + 4 * 133;

#[derive(Default)]
pub(super) struct Gap {
    sum: u64,
    count: u32,
    pub(super) peak: u32,
}
impl Gap {
    fn add(&mut self, t: u32) {
        self.sum += u64::from(t);
        self.count += 1;
        self.peak = self.peak.max(t.div_ceil(US));
    }
    pub(super) fn mean(&self) -> u64 {
        self.sum.checked_div(u64::from(self.count)).unwrap_or(0) / u64::from(US)
    }
}

pub(super) struct Stats {
    page: CachePage,
    left: &'static mut [u8; 32],
    right: &'static mut [u8; 32],
    pub(super) control: Gap,
    pub(super) chain: Gap,
    pub(super) skipped: u32,
    pub(super) held: u32,
    pub(super) late: u32,
}
impl Stats {
    pub(super) fn new() -> Self {
        static A: ConstStaticCell<Scratch> = ConstStaticCell::new(Scratch::EMPTY);
        let a = A.take();
        a.before.fill(0x96);
        a.after.fill(0x69);
        Self {
            page: CachePage::new(&mut a.bytes),
            left: &mut a.before,
            right: &mut a.after,
            control: Gap::default(),
            chain: Gap::default(),
            skipped: 0,
            held: 0,
            late: 0,
        }
    }
    pub(super) fn recheck(&mut self, expected: &Group) -> Result<()> {
        if core::hint::black_box(&*self.left) != &[0x96; 32]
            || core::hint::black_box(&*self.right) != &[0x69; 32]
        {
            return Err(Stop::Guard);
        }
        check::compare(
            expected,
            core::hint::black_box(self.page.storage().ok_or(Stop::Cancel)?),
        )
        .map_err(Stop::Data)
    }
}
fn prefix(port: &Port<'_>, tag: u32) -> Result<u32> {
    let c = port.command_sample().ok_or(Stop::Counter)?;
    let delta = c
        .tag
        .checked_sub(tag)
        .filter(|&n| n <= 1)
        .ok_or(Stop::Counter)?;
    Ok(66 * delta + check::prefix(c).ok_or(Stop::Counter)?)
}

impl Run {
    pub(super) async fn pair(
        &mut self,
        port: &Port<'_>,
        disk: &mut Drive<'_, '_, '_>,
        bank: &mut Bank,
        i: u32,
    ) -> Result<()> {
        let a = check::slot(i);
        let b = check::slot(i + 1);
        let (x, y) = (bank.lba[a], bank.lba[b]);
        let (first, second) = (&bank.data[a], &bank.data[b]);
        if x == y || first == second {
            return Err(Stop::NoSamples);
        }
        self.trial = i + 1;
        self.lba = x;
        self.before = None;
        self.after = None;
        let hold = i < HELD;
        let late = (HELD..HELD + LATE).contains(&i);
        if hold {
            // Explicitly preplanned control. No LCD work, reference
            // comparison or device request between these two reads.
            self.stage = "C66 CONTROL";
            let pre = port.bulk_in_stats().ok_or(Stop::Address)?;
            let old = port.probe_gap();
            let out = self.queue.page.storage().ok_or(Stop::Cancel)?;
            deadline(disk.read_eight_irq(x, out)).await?;
            deadline(disk.read_eight_irq(y, &mut bank.next.bytes)).await?;
            let (n, gap, assists) = port.probe_gap();
            if n != old.0 + 2 {
                return Err(Stop::Counter);
            }
            self.queue.control.add(gap);
            let post = port.bulk_in_stats().ok_or(Stop::Address)?;
            self.wd += check::payload_assists(pre, post, 128).ok_or(Stop::Counter)?
                + assists.checked_sub(old.2).ok_or(Stop::Counter)?;
            self.queue.recheck(first)?;
            bank.next.check(second, 0)?;
        }
        self.stage = if hold {
            "HOLD 132"
        } else if late {
            "LATE DISCARD"
        } else {
            "WITHDRAW"
        };
        self.cut = if hold {
            132
        } else if late {
            66
        } else {
            (i - HELD - LATE) % 133
        };
        let pre = port.bulk_in_stats().ok_or(Stop::Address)?;
        bank.next.arm(second, 0xff);
        let scratch = self.queue.page.storage().ok_or(Stop::Cancel)?;
        for (d, &v) in scratch
            .as_flattened_mut()
            .iter_mut()
            .zip(first.as_flattened())
        {
            *d = v ^ 0xff;
        }
        core::hint::black_box(scratch);
        let mut observed = None;
        let tag;
        let report;
        let elapsed;
        {
            let mut op = pin!(disk.read_queued_irq(x, y, &mut self.queue.page, |g| {
                // This callback must never run on a pre-poll withdrawal.
                if late && !port.discard_queued() {
                    observed = Some(Err(Stop::Cancel));
                } else {
                    observed = Some(check::compare(first, g).map_err(Stop::Data));
                }
            }));
            let start = cycles();
            if let Poll::Ready(r) = poll_fn(|cx| Poll::Ready(op.as_mut().poll(cx))).await {
                r?;
                return Err(Stop::Counter);
            }
            let launch = port.command_sample().ok_or(Stop::Counter)?;
            if launch.received || check::prefix(launch).is_none() {
                return Err(Stop::Counter);
            }
            tag = launch.tag;
            let mut at = None;
            for _ in 0..2_000_000 {
                let n = prefix(port, tag)?;
                if n >= self.cut {
                    at = Some(n);
                    break;
                }
                if !port.bulk_in_armed() {
                    // Race between the snapshot and the armed check.
                    let n = prefix(port, tag)?;
                    if n >= self.cut {
                        at = Some(n);
                        break;
                    }
                    deadline(op.as_mut()).await?;
                    return Err(Stop::Counter);
                }
                if cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ / 4 {
                    break;
                }
                for _ in 0..16 {
                    core::hint::spin_loop();
                }
            }
            let n = at.ok_or(if start == cycles() {
                Stop::Timer
            } else {
                Stop::Timeout
            })?;
            let cut = cycles();
            self.before = Some(n);
            if !(hold || late) && (!port.discard_queued() || port.discard_queued()) {
                return Err(Stop::Cancel);
            }
            let m = prefix(port, tag)?;
            self.after = Some(m);
            if m < n || (hold && (n != 132 || port.bulk_in_armed())) {
                return Err(Stop::Counter);
            }
            report = deadline(op.as_mut()).await?;
            elapsed = cycles().wrapping_sub(cut) / US;
            if !(hold || late) {
                if (n >= 66 && !report.issued) || (m < 66 && report.issued) {
                    return Err(Stop::Counter);
                }
                self.done += 1;
                self.tail += elapsed;
                self.peak = self.peak.max(elapsed);
                if n == m {
                    self.coverage[n as usize] += 1;
                    if n == 1 {
                        self.early_count += 1;
                        self.early_us += elapsed;
                        self.early_max = self.early_max.max(elapsed);
                    }
                } else {
                    self.raced += 1;
                }
            }
        }
        if port.bulk_in_armed()
            || prefix(port, tag)? != if report.issued { 132 } else { 66 }
            || observed.is_some() != (hold || late)
            || report.delivered != (hold || late)
            || report.cached != hold
            || (hold || late) && !report.issued
        {
            return Err(Stop::Cancel);
        }
        if let Some(check) = observed {
            check?;
        }
        self.queue.recheck(first)?;
        let post = port.bulk_in_stats().ok_or(Stop::Address)?;
        self.wd += check::payload_assists(pre, post, if report.issued { 128 } else { 64 })
            .ok_or(Stop::Counter)?
            + u32::from(report.assisted);
        if !report.issued {
            self.queue.skipped += 1;
        }
        if disk.take_queued(x, &mut bank.next.bytes) {
            return Err(Stop::Cancel);
        }
        bank.next.check(second, 0xff)?;
        if disk.take_queued(y, &mut bank.next.bytes) != hold
            || disk.take_queued(y, &mut bank.next.bytes)
        {
            return Err(Stop::Cancel);
        }
        if hold {
            self.queue.held += 1;
            self.queue.chain.add(report.gap.ok_or(Stop::Counter)?);
        } else {
            if late {
                self.queue.late += 1;
            }
            bank.next.check(second, 0xff)?;
            self.stage = "AFTER CANCEL";
            self.lba = y;
            deadline(disk.read_eight_irq(y, &mut bank.next.bytes)).await?;
            let c = port.command_sample().ok_or(Stop::Counter)?;
            if c.tag != tag + 2 || check::prefix(c) != Some(66) {
                return Err(Stop::Counter);
            }
            let final_stats = port.bulk_in_stats().ok_or(Stop::Address)?;
            self.wd += check::payload_assists(post, final_stats, 64).ok_or(Stop::Counter)?
                + c.assisted.count_ones();
        }
        bank.next.check(second, 0)?;
        Self::check_guards(port)?;
        self.header(port, &bank.header).await?;
        self.queue.recheck(first)?;
        bank.next.check(second, 0)?;
        Self::check_guards(port)?;
        if port.diagnostics().recoveries != 0 {
            return Err(Stop::Recovery);
        }
        self.verified += 1;
        Ok(())
    }
}
