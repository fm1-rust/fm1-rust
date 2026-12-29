//! Separate application. No audio, BLE, filesystem mount or disk writes.
#[path = "../usb-browser/embassy_clock.rs"]
mod embassy_clock;
#[path = "screen.rs"]
mod screen;

#[cfg(feature = "usb-queue")]
#[path = "queued.rs"]
mod queued;
use crate::check::{self, Difference, Group, N, SEARCH};
use core::{future::poll_fn, pin::pin, task::Poll};
use embassy_time::{Duration, with_timeout};
#[cfg(not(feature = "usb-queue"))]
use fm1::usb_host::ProbeTarget;
use fm1::{
    time::{Timers, cycles, ticks},
    usb::UsbPort,
    usb_host::{Error, Port},
};
use fm1_fat32::usb::{self, Drive};
use screen::Screen;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Reference,
    Command,
    Recheck,
}

impl Mode {
    fn irq(self) -> bool {
        matches!(self, Self::Command)
    }
    fn name(self) -> &'static str {
        match self {
            Self::Reference => "FIND DATA",

            Self::Command => {
                if cfg!(feature = "usb-queue") {
                    "PAIR"
                } else {
                    "C66"
                }
            }

            Self::Recheck => "POLL AGAIN",
        }
    }
}

#[derive(Clone, Copy)]
enum Stop {
    Usb(Error),
    Timeout,
    Header(Difference),
    Data(Difference),
    InvalidHeader,
    ChangedSize,
    NoSamples,
    Counter,
    Cancel,
    Late(Difference),
    Recovery,
    Guard,
    DmaGuard(&'static str, usize),
    Timer,
    Address,
}
impl From<Error> for Stop {
    fn from(e: Error) -> Self {
        Self::Usb(e)
    }
}
type Result<T> = core::result::Result<T, Stop>;

#[repr(C)]
#[derive(Clone, Copy)]
struct Scratch {
    before: [u8; 32],
    bytes: Group,
    after: [u8; 32],
}
impl Scratch {
    const EMPTY: Self = Self {
        before: [0; 32],
        bytes: [[0; 512]; 8],
        after: [0; 32],
    };
    fn arm(&mut self, expected: &Group, mask: u8) {
        self.before.fill(0x96);
        self.after.fill(0x69);
        for (out, &byte) in self
            .bytes
            .as_flattened_mut()
            .iter_mut()
            .zip(expected.as_flattened())
        {
            *out = byte ^ mask;
        }
        core::hint::black_box(self);
    }
    fn intact(&mut self) -> Result<()> {
        let sample = core::hint::black_box(self);
        if sample.before != [0x96; 32] || sample.after != [0x69; 32] {
            return Err(Stop::Guard);
        }
        Ok(())
    }
    fn check(&mut self, expected: &Group, mask: u8) -> Result<()> {
        self.intact()?;
        check::unchanged(expected, &core::hint::black_box(self).bytes, mask).map_err(Stop::Late)
    }
}
struct Bank {
    data: [Group; N],
    lba: [u32; N],
    size: u32,
    header: [u8; 8],
    #[cfg(not(feature = "usb-queue"))]
    scratch: Scratch,
    next: Scratch,
}
impl Bank {
    const EMPTY: Self = Self {
        data: [[[0; 512]; 8]; N],
        lba: [0; N],
        size: 0,
        header: [0; 8],
        next: Scratch::EMPTY,

        #[cfg(not(feature = "usb-queue"))]
        scratch: Scratch {
            before: [0x96; 32],
            bytes: [[0; 512]; 8],
            after: [0x69; 32],
        },
    };
}

const US: u32 = Timers::CRYSTAL_HZ / 1_000_000;
#[cfg(not(feature = "usb-queue"))]
const TRIALS: u32 = check::TRIALS;
#[cfg(feature = "usb-queue")]
const TRIALS: u32 = queued::TRIALS;
const BOUNDARIES: usize = if cfg!(feature = "usb-queue") { 133 } else { 67 };
struct Run {
    mode: Mode,
    stage: &'static str,
    lba: u32,
    step: u32,
    last: u32,
    ep0: u32,
    ret: u32,
    wd: u32,
    trial: u32,
    cut: u32,
    before: Option<u32>,
    after: Option<u32>,
    done: u32,
    verified: u32,
    #[cfg(feature = "usb-queue")]
    queue: queued::Stats,
    coverage: [u16; BOUNDARIES],
    raced: u32,
    tail: u32,
    peak: u32,
    early_us: u32,
    early_max: u32,
    early_count: u32,
    req: Option<(u8, [u8; 8])>,
    enum_ms: u32,
    last_status: Option<u32>,
}
impl Run {
    fn new() -> Self {
        Self {
            mode: Mode::Reference,
            stage: "READY",
            lba: 0,
            step: 0,
            last: 0,
            ep0: 0,
            ret: 0,
            wd: 0,
            trial: 0,
            cut: 0,
            before: None,
            after: None,
            done: 0,
            verified: 0,
            #[cfg(feature = "usb-queue")]
            queue: queued::Stats::new(),
            coverage: [0; BOUNDARIES],
            raced: 0,
            tail: 0,
            peak: 0,
            early_us: 0,
            early_max: 0,
            early_count: 0,
            req: None,
            enum_ms: 0,
            last_status: None,
        }
    }
    fn clean(&self) -> bool {
        #[cfg(feature = "usb-queue")]
        let counts = self.done == 4 * 133 && self.queue.held == 128 && self.queue.late == 64;
        #[cfg(not(feature = "usb-queue"))]
        let counts = self.done == TRIALS;
        counts
            && self.verified == TRIALS
            && self.wd == 0
            && self.ret == 0
            && self.early_count != 0
            && self.coverage.iter().all(|&n| n != 0)
    }
    fn refresh(&mut self, s: &mut Screen<'_>) {
        if ticks().wrapping_sub(self.last) >= Timers::TICK_HZ / 4 {
            self.last = ticks();
            s.show(self, None);
        }
    }
    fn check_guards(port: &Port<'_>) -> Result<()> {
        if let Some((area, offset)) = port.probe_guard_failure() {
            return Err(Stop::DmaGuard(area, offset));
        }
        Ok(())
    }
    async fn header(&mut self, port: &Port<'_>, expected: &[u8; 8]) -> Result<()> {
        self.stage = "GET DESCRIPTOR";
        let h = deadline(port.probe_device_header()).await?;
        for (offset, (&expected, got)) in expected.iter().zip(h).enumerate() {
            if expected != got {
                return Err(Stop::Header(Difference {
                    offset,
                    expected,
                    got,
                }));
            }
        }
        self.ep0 += 1;
        Ok(())
    }
    async fn reference(
        &mut self,
        port: &Port<'_>,
        disk: &mut Drive<'_, '_, '_>,
        bank: &mut Bank,
        screen: &mut Screen<'_>,
    ) -> Result<()> {
        self.stage = "EP0 REFERENCE";
        bank.size = disk.blocks();
        bank.header = deadline(port.probe_device_header()).await?;
        if bank.header[..2] != [18, 1] || !matches!(bank.header[7], 8 | 16 | 32 | 64) {
            return Err(Stop::InvalidHeader);
        }
        self.ep0 += 1;
        let mut n = 0;
        for i in 0..SEARCH {
            Self::check_guards(port)?;
            let lba = check::candidate(bank.size, i).ok_or(Stop::NoSamples)?;
            if bank.lba[..n].contains(&lba) {
                continue;
            }
            self.lba = lba;
            self.stage = "SELECT DATA";
            self.refresh(screen);
            deadline(disk.read(lba, &mut bank.data[n])).await?;
            if !check::distinct(&bank.data[n]) || bank.data[..n].contains(&bank.data[n]) {
                continue;
            }
            self.stage = "8 SINGLE READS";
            bank.next.arm(&bank.data[n], 0xff);
            for (sector, output) in (lba..).zip(&mut bank.next.bytes) {
                deadline(disk.read(sector, core::slice::from_mut(output))).await?;
            }
            bank.next.intact()?;
            check::compare(&bank.data[n], &bank.next.bytes).map_err(Stop::Data)?;
            self.header(port, &bank.header).await?;
            bank.lba[n] = lba;
            n += 1;
            self.step += 1;
            if n == N {
                return Ok(());
            }
        }
        Err(Stop::NoSamples)
    }
    // The reader retains its command future. The consumer takes back
    // its only destination before the reader polls to completion. No
    // descriptor, LCD update or role change between the two commands.
    #[cfg(not(feature = "usb-queue"))]
    async fn pair(
        &mut self,
        port: &Port<'_>,
        disk: &mut Drive<'_, '_, '_>,
        bank: &mut Bank,
        i: u32,
    ) -> Result<()> {
        self.trial = i + 1;
        self.before = None;
        self.after = None;
        self.cut = check::cut(i);
        let a = check::slot(i);
        let b = check::slot(i + 1);
        let reference = &bank.data[a];
        let following = &bank.data[b];
        let x = bank.lba[a];
        let y = bank.lba[b];
        if x == y || reference == following {
            return Err(Stop::NoSamples);
        }
        self.lba = x;
        self.stage = "SUBMIT";
        let pre = port.bulk_in_stats().ok_or(Stop::Address)?;
        let previous = port.command_sample();
        bank.scratch.arm(reference, 0xff);
        bank.next.arm(following, 0xff);
        let finish;
        let reuse = 0x40 | (i.to_le_bytes()[0] & 0x3f);
        {
            let target = ProbeTarget::new(&mut bank.scratch.bytes);
            let mut op = pin!(disk.probe_finish_eight(x, &target));
            if let Poll::Ready(result) = poll_fn(|cx| Poll::Ready(op.as_mut().poll(cx))).await {
                result?;
                return Err(Stop::Counter);
            }
            self.stage = "WITHDRAW";
            let start = cycles();
            let mut sample = None;
            for _ in 0..2_000_000 {
                let armed = port.bulk_in_armed();
                let p = port.command_sample().ok_or(Stop::Address)?;
                let n = check::prefix(p).ok_or(Stop::Counter)?;
                if n >= self.cut {
                    sample = Some((p.tag, n));
                    break;
                }
                if !armed || cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ / 4 {
                    break;
                }
                for _ in 0..16 {
                    core::hint::spin_loop();
                }
            }
            let Some((tag, n)) = sample else {
                // Propagate a terminal transport error instead of crediting
                // it as a short command. Deadline expiry stops this run.
                if !port.bulk_in_armed() {
                    deadline(op.as_mut()).await?;
                    return Err(Stop::Counter);
                }
                return Err(if cycles() == start {
                    Stop::Timer
                } else {
                    Stop::Timeout
                });
            };
            let began = cycles();
            let old = target.withdraw().ok_or(Stop::Cancel)?;
            let p = port.command_sample().ok_or(Stop::Address)?;
            let m = check::prefix(p).ok_or(Stop::Counter)?;
            self.before = Some(n);
            self.after = Some(m);
            if n > m
                || p.tag != tag
                || previous.is_some_and(|q| q.tag.checked_add(1) != Some(tag))
                || target.withdraw().is_some()
            {
                return Err(Stop::Cancel);
            }
            // Use the returned reference while the future is still live.
            // Every byte must retain its old value until the CPU repaints it.
            check::unchanged(reference, core::hint::black_box(&*old), 0xff).map_err(Stop::Late)?;
            for (dst, &src) in old
                .as_flattened_mut()
                .iter_mut()
                .zip(reference.as_flattened())
            {
                *dst = src ^ reuse;
            }
            core::hint::black_box(&*old);
            self.stage = "FINISH";
            deadline(op.as_mut()).await?;
            let elapsed = cycles().wrapping_sub(began) / US;
            finish = port.command_sample().ok_or(Stop::Address)?;
            if finish.tag != tag
                || check::prefix(finish) != Some(66)
                || port.bulk_in_armed()
                || target.withdraw().is_some()
            {
                return Err(Stop::Cancel);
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
            // The old destination stays independently live through CSW.
            check::unchanged(reference, core::hint::black_box(&*old), reuse).map_err(Stop::Late)?;
        }
        bank.scratch.intact()?;
        Self::check_guards(port)?;
        self.lba = y;
        self.stage = "NEXT READ";
        if i.is_multiple_of(2) {
            let target = ProbeTarget::new(&mut bank.next.bytes);
            deadline(disk.probe_finish_eight(y, &target)).await?;
            if target.withdraw().is_some() {
                return Err(Stop::Cancel);
            }
        } else {
            deadline(disk.read_eight_irq(y, &mut bank.next.bytes)).await?;
        }
        let second = port.command_sample().ok_or(Stop::Address)?;
        if finish.tag.checked_add(1) != Some(second.tag)
            || check::prefix(second) != Some(66)
            || port.bulk_in_armed()
        {
            return Err(Stop::Counter);
        }
        let post = port.bulk_in_stats().ok_or(Stop::Address)?;
        self.wd += check::payload_assists(pre, post, 128).ok_or(Stop::Counter)?
            + finish.assisted.count_ones()
            + second.assisted.count_ones();
        bank.next.intact()?;
        check::compare(following, &bank.next.bytes).map_err(Stop::Data)?;
        self.verified += 1;
        bank.scratch.check(reference, reuse)?;
        Self::check_guards(port)?;
        self.header(port, &bank.header).await?;
        bank.scratch.check(reference, reuse)?;
        bank.next.check(following, 0)?;
        Self::check_guards(port)?;
        let d = port.diagnostics();
        if d.recoveries != 0 {
            return Err(Stop::Recovery);
        }
        Ok(())
    }
    async fn session(
        &mut self,
        port: &Port<'_>,
        bank: &mut Bank,
        screen: &mut Screen<'_>,
    ) -> Result<()> {
        let bus = usb::BusState::new();
        let then = cycles();
        let device = with_timeout(Duration::from_secs(12), usb::enumerate(port, &bus)).await;
        self.enum_ms = cycles().wrapping_sub(then) / (US * 1000);
        let device = device.map_err(|_| Stop::Timeout)??;
        self.stage = "OPEN DISK";
        let mut disk = with_timeout(Duration::from_secs(8), device.open())
            .await
            .map_err(|_| Stop::Timeout)??;
        if port.bulk_in_stats().is_some() != self.mode.irq() {
            return Err(Stop::Address);
        }
        if self.mode == Mode::Reference {
            return self.reference(port, &mut disk, bank, screen).await;
        }
        if disk.blocks() != bank.size {
            return Err(Stop::ChangedSize);
        }
        if self.mode == Mode::Recheck {
            for i in 0..N {
                self.lba = bank.lba[i];
                self.header(port, &bank.header).await?;
                self.stage = "POLL AGAIN";
                bank.next.arm(&bank.data[i], 0xff);
                deadline(disk.read(self.lba, &mut bank.next.bytes)).await?;
                bank.next.intact()?;
                check::compare(&bank.data[i], &bank.next.bytes).map_err(Stop::Data)?;
                Self::check_guards(port)?;
            }
            return Ok(());
        }
        self.header(port, &bank.header).await?;
        for i in 0..TRIALS {
            self.pair(port, &mut disk, bank, i).await?;
            self.refresh(screen);
        }
        Ok(())
    }
    async fn connection(
        &mut self,
        port: &Port<'_>,
        bank: &mut Bank,
        screen: &mut Screen<'_>,
    ) -> Result<()> {
        let result = self.session(port, bank, screen).await;
        let d = port.diagnostics();
        self.ret = self.ret.saturating_add(d.packet_retries);
        self.last_status = port.command_sample().and_then(check::prefix);
        self.req = port.probe_control_timeout();
        result?;
        Self::check_guards(port)?;
        if d.recoveries != 0 {
            return Err(Stop::Recovery);
        }
        Ok(())
    }
    async fn phase(
        &mut self,
        token: UsbPort,
        mode: Mode,
        bank: &mut Bank,
        screen: &mut Screen<'_>,
    ) -> Result<UsbPort> {
        self.mode = mode;
        self.stage = "ENUMERATE";
        self.step = 0;
        self.lba = 0;
        self.last_status = None;
        self.req = None;

        self.enum_ms = 0;
        screen.show(self, None);
        self.last = ticks();
        if !mode.irq() {
            // SAFETY: Powered, qualified black FM-1 test setup only. One
            // CPU0 owner, USB0 masked. The idle hooks cannot access SIE.
            // Assume RX and EP0 TX confined to their aligned 2 KiB areas,
            // EP1 TX reads within 68 bytes, no access before publication,
            // clean retirement plus SSYNC, terminal errors and reset
            // quiescing the controller before a buffer is reused.
            let mut host = unsafe { token.into_storage_host() };
            self.connection(&host.embassy_port(), bank, screen).await?;
            return Ok(host.into_port());
        }
        // SAFETY: The same bounds and retirement assumptions apply. RX
        // shares a single permanent region with EP0. Assume an inactive
        // endpoint does no DMA and reset/reissue clear stale state. CPU0
        // owns the controller, critical sections and SOFT0 waiter. Only
        // IRQ 9 and the independent TIMER5 tick below enter the pump.
        // TIMER4 is running. All trial reads use the same DMA map.
        let mut host = unsafe { token.into_interrupt_storage_host() };
        host.with_port_async(async |p| self.connection(p, bank, screen).await)
            .await?;
        Ok(host.into_port())
    }
    async fn run(
        &mut self,
        token: UsbPort,
        bank: &mut Bank,
        screen: &mut Screen<'_>,
    ) -> Result<()> {
        let token = self.phase(token, Mode::Reference, bank, screen).await?;
        let token = self.phase(token, Mode::Command, bank, screen).await?;
        let _idle = self.phase(token, Mode::Recheck, bank, screen).await?;
        self.stage = "LATE CHECK";
        let i = TRIALS - 1;
        #[cfg(feature = "usb-queue")]
        self.queue.recheck(&bank.data[check::slot(i)])?;
        #[cfg(not(feature = "usb-queue"))]
        bank.scratch.check(
            &bank.data[check::slot(i)],
            0x40 | (i.to_le_bytes()[0] & 0x3f),
        )?;
        self.stage = "COMPLETE";
        Ok(())
    }
}
async fn deadline<T>(f: impl Future<Output = core::result::Result<T, Error>>) -> Result<T> {
    // A deadline wake can also poll an already completed operation.
    // Reject that late success, even if the work wins the timeout race.
    let start = cycles();
    let result = with_timeout(Duration::from_secs(2), f)
        .await
        .map_err(|_| Stop::Timeout)?;
    if cycles().wrapping_sub(start) >= 2 * Timers::CRYSTAL_HZ {
        return Err(Stop::Timeout);
    }
    result.map_err(Stop::Usb)
}

#[fm1_rticx::app(dispatchers = [SOFT0])]
mod app {
    use super::{Bank, Run, Screen};
    use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use fm1::{
        Board, Cpu0,
        display::{Display, SpiClock},
        enter_download_mode,
        time::{Timers, cycles, ticks},
        usb::UsbPort,
        usb_host,
    };
    use fm1_controls::{Button, Controls, Leds, ScanQueue, ScanReceiver, ScanSender, TapHold};
    use fm1_rticx::time::{Clock, Timer5};
    use static_cell::ConstStaticCell;
    // Only a lamp and input gate. Publication of the scan uses the queue.
    static WAITING: AtomicBool = AtomicBool::new(false);
    #[shared]
    struct Shared {}
    #[init]
    fn init() -> (Shared, TaskInits) {
        let mut board = Board::take().expect("CPU0 board");
        if board.panel.button().is_pressed() {
            enter_download_mode();
        }
        static SCANS: ConstStaticCell<ScanQueue<4>> = ConstStaticCell::new(ScanQueue::new());
        let (sender, receiver) = SCANS.take().split();
        let port = board.take_usb().expect("USB0");
        let display = board.display.init_with_clock(SpiClock::Div1).expect("LCD");
        (
            Shared {},
            TaskInits {
                panel: Panel {
                    timer: Clock::start(board.timers.with_panel_scan_rate()),
                    controls: board.panel.into_controls().into(),
                    exit: TapHold::new(2 * Timers::TICK_HZ),
                    sender,
                },
                test: Test {
                    port: Some(port.into()),
                    display: display.into(),
                    receiver,
                },
            },
        )
    }
    #[post_init]
    fn start() {
        Test::spawn(()).expect("one task");
    }
    #[task(binds=TIMER5,priority=3)]
    struct Panel {
        timer: Timer5,
        controls: Cpu0<Controls>,
        exit: TapHold,
        sender: ScanSender<'static, 4>,
    }
    impl RticTask for Panel {
        fn exec(&mut self) {
            let before = ticks();
            self.timer.on_interrupt();
            if before != ticks() {
                usb_host::on_usb0_tick();
            }
            super::embassy_clock::on_interrupt();
            // Keep a visible heartbeat and the exit button independent
            // of SOFT0 and USB progress, including on the result screen.
            let mut leds = Leds::default();
            leds.set(
                Button::Play,
                ticks() % Timers::TICK_HZ < Timers::TICK_HZ / 2,
            );
            leds.set(Button::Sel, WAITING.load(Relaxed));
            if let Some(scan) = self.controls.scan(&leds) {
                if self.exit.update_level(scan.is_down(Button::Play), ticks()) {
                    enter_download_mode();
                }
                if scan.pressed(Button::Sel)
                    && WAITING.load(Relaxed)
                    && self.sender.try_send(scan, cycles()).is_ok()
                {
                    WAITING.store(false, Relaxed);
                }
            }
        }
    }
    #[task(binds=USB0,priority=2,init=generated)]
    struct UsbIn;
    impl RticTask for UsbIn {
        fn exec(&mut self) {
            usb_host::on_usb0_interrupt();
        }
    }

    #[async_task(priority = 1)]
    struct Test {
        port: Option<Cpu0<UsbPort>>,
        display: Cpu0<Display>,
        receiver: ScanReceiver<'static, 4>,
    }
    impl RticAsyncTask for Test {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            static BANK: ConstStaticCell<Bank> = ConstStaticCell::new(Bank::EMPTY);
            let mut screen = Screen::new(&mut self.display);
            let mut run = Run::new();
            screen.show(&run, None);
            WAITING.store(true, Relaxed);
            let _ = self.receiver.recv().await;
            let port = self.port.take().expect("one USB0 owner").into_inner();
            let result = run.run(port, BANK.take(), &mut screen).await;
            screen.show(&run, Some(result));
            loop {
                WAITING.store(true, Relaxed);
                let _ = self.receiver.recv().await;
                screen.details(&run);
                WAITING.store(true, Relaxed);
                let _ = self.receiver.recv().await;
                screen.show(&run, Some(result));
            }
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fm1::enter_download_mode()
}
