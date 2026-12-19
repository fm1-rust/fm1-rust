#[cfg(any(test, target_os = "none"))]
#[path = "analysis.rs"]
mod analysis;
#[cfg(target_os = "none")]
#[path = "embassy_clock.rs"]
mod embassy_clock;
#[cfg(any(test, target_os = "none"))]
#[path = "list.rs"]
mod list;
#[cfg(target_os = "none")]
#[path = "monitor.rs"]
mod monitor;
#[cfg(target_os = "none")]
#[path = "screen.rs"]
mod screen;
#[cfg(target_os = "none")]
#[path = "stress.rs"]
mod stress;

#[cfg(target_os = "none")]
enum Stop {
    Read(Error<fm1::usb_host::Error>),
    Mismatch { lba: u32, byte: u16 },
}

#[cfg(target_os = "none")]
use fm1_fat32::Error;

#[cfg(target_os = "none")]
impl From<Error<fm1::usb_host::Error>> for Stop {
    fn from(error: Error<fm1::usb_host::Error>) -> Self {
        Self::Read(error)
    }
}

#[cfg(target_os = "none")]
#[fm1_rticx::app(dispatchers = [SOFT0])]
mod app {
    use super::{
        Stop, analysis,
        list::List,
        monitor::{Monitor, Report},
        screen::Screen,
        stress::{Fault, Group, Pass},
    };
    use crate::DIAGNOSTIC;
    use embassy_time::{Duration, with_timeout};
    use fm1::{
        Board, Cpu0,
        display::{Display, SpiClock},
        enter_download_mode,
        time::{Timers, cycles, ticks},
        usb::UsbPort,
        usb_host::{Error as UsbError, Port, StorageHost},
    };
    use fm1_controls::{
        Button, Controls, Encoder, Leds, ScanQueue, ScanReceiver, ScanSender, TapHold,
    };
    use fm1_fat32::{BlockDevice, Error, File, Volume, usb};
    use fm1_rticx::time::{Clock, ExtU32, Timebase, Timer5};
    use static_cell::ConstStaticCell;
    use wavegraph_rbox::anlz;

    #[shared]
    struct Shared {}

    #[init]
    fn init() -> (Shared, TaskInits) {
        let mut board = Board::take().expect("CPU0 board");
        if board.panel.button().is_pressed() {
            enter_download_mode();
        }
        static SCANS: ConstStaticCell<ScanQueue<16>> = ConstStaticCell::new(ScanQueue::new());
        let (sender, receiver) = SCANS.take().split();
        let port = board.take_usb().expect("sole USB owner");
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
                browser: Browser {
                    port: Some(port.into()),
                    display: display.into(),
                    receiver,
                },
            },
        )
    }

    #[post_init]
    fn start() {
        Browser::spawn(()).expect("one browser");
    }

    #[task(binds = TIMER5, priority = 2)]
    struct Panel {
        timer: Timer5,
        controls: Cpu0<Controls>,
        exit: TapHold,
        sender: ScanSender<'static, 16>,
    }
    impl RticTask for Panel {
        fn exec(&mut self) {
            self.timer.on_interrupt();
            super::embassy_clock::on_interrupt();
            if let Some(scan) = self.controls.scan(&Leds::default()) {
                // Keep the way back to M-Flasher independent of every USB wait.
                if self.exit.update_level(scan.is_down(Button::Play), ticks()) {
                    enter_download_mode();
                }
                if scan.encoder_delta(Encoder::Select) != 0
                    || scan.pressed(Button::Home)
                    || scan.pressed(Button::Sel)
                    || scan.released(Button::Play)
                {
                    let _ = self.sender.try_send(scan, cycles());
                }
            }
        }
    }

    #[async_task(priority = 1)]
    struct Browser {
        port: Option<Cpu0<UsbPort>>,
        display: Cpu0<Display>,
        receiver: ScanReceiver<'static, 16>,
    }
    impl RticAsyncTask for Browser {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            let port = self.port.take().expect("one browser").into_inner();
            let mut screen = Screen::new(&mut self.display);
            // SAFETY: This bench image requires a qualified host setup with
            // exclusive USB0 access, EP0/EP1 RX writes within 2 KiB each and
            // CPU/DMA ownership handoff on completion, reset, and disconnect.
            // No USB device task or USB interrupt handler runs alongside it.
            let mut host = unsafe { port.into_storage_host() };
            // Keep the diagnostic's two comparison buffers off the stack.
            // The browser build needs neither the buffers nor the raw reads.
            static BUFFERS: ConstStaticCell<[Group; 2]> = ConstStaticCell::new([[[0; 512]; 8]; 2]);
            let mut buffers = DIAGNOSTIC.then(|| BUFFERS.take());
            loop {
                screen.waiting();
                // Each attempt drops the drive, pipes, and bus state before
                // we retry or wait for a button on a frozen diagnostic.
                while let Err(failure) = attempt(
                    &mut host,
                    &mut screen,
                    &mut self.receiver,
                    buffers.as_deref_mut(),
                )
                .await
                {
                    if let Failure::Stopped(activity, err, report) = failure {
                        stopped(&mut screen, &mut self.receiver, activity, err, &report).await;
                        break;
                    }
                }
            }
        }
    }

    enum Failure {
        Absent,
        Stopped(&'static str, Stop, Report),
    }

    async fn attempt(
        host: &mut StorageHost,
        screen: &mut Screen<'_>,
        input: &mut ScanReceiver<'_, 16>,
        buffers: Option<&mut [Group; 2]>,
    ) -> Result<(), Failure> {
        let port = host.embassy_port().with_bulk_in_probe();
        let bus = usb::BusState::new();
        let setup_failed = |err| {
            if err == UsbError::Disconnected {
                return Failure::Absent;
            }
            let report = Report {
                transport: port.diagnostics(),
                ..Report::default()
            };
            Failure::Stopped("USB setup", Stop::Read(Error::Device(err)), report)
        };
        let device = usb::enumerate(&port, &bus).await.map_err(setup_failed)?;
        let disk = device.open().await.map_err(setup_failed)?;

        // A queued button press must not open a file on a new drive.
        while input.try_recv().is_ok() {}
        let mut monitor = Monitor::new(disk);
        let mut activity = "Mount";
        session(screen, input, &port, &mut monitor, buffers, &mut activity)
            .await
            .map_err(|err| Failure::Stopped(activity, err, monitor.report))
    }

    async fn stopped(
        screen: &mut Screen<'_>,
        input: &mut ScanReceiver<'_, 16>,
        activity: &str,
        err: Stop,
        report: &Report,
    ) {
        screen.stopped(activity, err, report);
        if DIAGNOSTIC {
            // A PLAY tap queued during a stalled read must not erase the report.
            while input.try_recv().is_ok() {}
            while let Ok(frame) = input.recv().await {
                if frame.scan.released(Button::Play) {
                    break;
                }
            }
        } else {
            Clock::delay(1500.millis()).await;
        }
    }

    enum Action {
        Switch,
        Reconnect,
    }

    async fn session(
        screen: &mut Screen<'_>,
        input: &mut ScanReceiver<'_, 16>,
        port: &Port<'_>,
        disk: &mut Monitor<'_, '_, '_>,
        mut buffers: Option<&mut [Group; 2]>,
        activity: &mut &'static str,
    ) -> Result<(), Stop> {
        let mut pass = Pass::default();
        let mut paused = false;
        loop {
            if let Some(groups) = buffers.as_deref_mut() {
                *activity = "Stress";
                if let Action::Reconnect =
                    run(screen, input, disk, groups, &mut pass, &mut paused).await?
                {
                    return Ok(());
                }
            }
            *activity = "Mount";
            let mut volume = Volume::mount(&mut *disk).await?;
            if let Action::Reconnect = browse(screen, input, port, &mut volume, activity).await? {
                return Ok(());
            }
            // Drop the volume and all its cursors before returning to raw I/O.
        }
    }

    async fn run(
        screen: &mut Screen<'_>,
        input: &mut ScanReceiver<'_, 16>,
        disk: &mut Monitor<'_, '_, '_>,
        buffers: &mut [Group; 2],
        pass: &mut Pass,
        paused: &mut bool,
    ) -> Result<Action, Stop> {
        screen.dashboard(&disk.report, *paused);
        let mut paint = cycles();
        loop {
            // Pause only at group boundaries. Never cancel an in-flight
            // transfer to service the foreground controls.
            let event = if *paused {
                input.recv().await
            } else {
                input.try_recv()
            };
            if let Ok(frame) = event {
                if frame.scan.released(Button::Play) {
                    return Ok(Action::Reconnect);
                }
                if frame.scan.pressed(Button::Home) {
                    return Ok(Action::Switch);
                }
                if frame.scan.pressed(Button::Sel) {
                    *paused = !*paused;
                    screen.dashboard(&disk.report, *paused);
                    paint = cycles();
                }
                continue;
            }
            pass.check(disk.blocks, buffers, async |lba, dst| {
                disk.read(lba, dst).await
            })
            .await
            .map_err(|err| match err {
                Fault::Usb(err) => Stop::Read(Error::Device(err)),
                Fault::Mismatch { lba, byte } => Stop::Mismatch { lba, byte },
            })?;
            disk.report.verified = pass.verified;
            if pass.verified == 1 || cycles().wrapping_sub(paint) >= Timers::CRYSTAL_HZ / 4 {
                screen.dashboard(&disk.report, false);
                paint = cycles();
            }
        }
    }

    async fn browse<D: BlockDevice<Error = UsbError>>(
        screen: &mut Screen<'_>,
        input: &mut ScanReceiver<'_, 16>,
        port: &Port<'_>,
        volume: &mut Volume<D>,
        activity: &mut &'static str,
    ) -> Result<Action, Error<UsbError>> {
        *activity = "Root";
        let mut list = List::root(volume.open_root());
        list.load(volume).await?;
        screen.directory(&list);
        let mut viewing = false;
        loop {
            // Cached directory entries and waveforms can stay on screen
            // indefinitely without another transfer. Time out only the
            // cancellable input wait, never a live USB or filesystem read.
            let event = with_timeout(Duration::from_millis(100), input.recv()).await;
            if port.disconnected().await {
                return Ok(Action::Reconnect);
            }
            let frame = match event {
                Ok(Ok(frame)) => frame,
                Ok(Err(_)) => return Ok(Action::Reconnect),
                Err(_) => continue,
            };
            let scan = frame.scan;
            if scan.released(Button::Play) {
                return Ok(Action::Reconnect);
            }
            if scan.pressed(Button::Home) {
                if !viewing {
                    if DIAGNOSTIC && list.path.is_empty() {
                        return Ok(Action::Switch);
                    }
                    *activity = "Parent";
                    list.back(volume).await?;
                }
                viewing = false;
            } else if viewing {
                continue;
            } else if scan.pressed(Button::Sel) {
                *activity = "Open";
                match list.open(volume).await {
                    Ok(Some(mut file)) => {
                        let name = list.rows[list.selected()].name.as_str();
                        *activity = "File";
                        inspect(screen, volume, name, &mut file).await?;
                        viewing = true;
                        continue;
                    }
                    Err(Error::InvalidName | Error::NameTooLong) => {
                        screen.status(
                            "Cannot open path",
                            "Name or folder depth limit",
                            "HOME back",
                        );
                        viewing = true;
                        continue;
                    }
                    Ok(None) => {}
                    Err(err) => return Err(err),
                }
            } else {
                let delta = scan.encoder_delta(Encoder::Select);
                *activity = if delta < 0 {
                    "Scroll up"
                } else {
                    "Scroll down"
                };
                list.turn(volume, delta).await?;
            }
            screen.directory(&list);
        }
    }

    async fn inspect<D: BlockDevice<Error = UsbError>>(
        screen: &mut Screen<'_>,
        volume: &mut Volume<D>,
        name: &str,
        file: &mut File,
    ) -> Result<(), Error<UsbError>> {
        let mut header = [0; 32];
        let count = volume.read_file(file, &mut header).await?;
        let data = &header[..count];
        if data.starts_with(b"PMAI") {
            screen.status("Reading ANLZ", "Waveform and beat grid", "Loading...");
            match analysis::read(volume, file).await {
                Ok(summary) => screen.analysis(name, file.size(), &summary),
                Err(anlz::Error::Read(error)) => return Err(error),
                Err(_) => screen.status("Invalid ANLZ", "Cannot read analysis data", "HOME back"),
            }
        } else {
            screen.bytes(name, file.size(), data);
        }
        Ok(())
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fm1::enter_download_mode()
}
