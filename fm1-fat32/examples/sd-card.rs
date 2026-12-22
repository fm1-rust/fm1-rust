//! List a microSD card's root directory and check its reads.
//!
//! The card sits on the m-card adapter between the LCD cable and the main
//! board. Tap PLAY to start the card again, for example after swapping it. Hold
//! PLAY at boot or for two seconds while running to enter download mode.
//! Tap SAVE to reboot normally with the card still inserted.
//! Solid red PLAY means SPI1 failed. The display can no longer report errors.
//!
//! The app reads each sector twice from one end of the card to the other and
//! compares the copies. The display is redrawn between reads over the same bus.
#![cfg_attr(target_os = "none", no_std)]
#![cfg_attr(target_os = "none", no_main)]
#![allow(missing_docs, reason = "RTICX generates public task types.")]

#[cfg(not(target_os = "none"))]
fn main() {}

#[cfg(target_os = "none")]
#[fm1_rticx::app(dispatchers = [SOFT0])]
mod app {
    use core::{
        fmt::Write,
        sync::atomic::{AtomicBool, Ordering::Relaxed},
    };
    use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
    use fm1::{
        Board, Cpu0,
        display::{
            Display, SpiClock,
            graphics::{
                Framebuffer,
                embedded_graphics::{
                    mono_font::{MonoTextStyleBuilder, ascii::FONT_9X15_BOLD},
                    pixelcolor::Rgb565,
                    prelude::*,
                    text::{Baseline, Text},
                },
            },
            on_spi1_interrupt,
        },
        enter_download_mode,
        power::Power,
        time::{Timers, cycles, ticks},
    };
    use fm1_controls::{Button, Controls, Leds, TapHold};
    use fm1_fat32::{BLOCK_SIZE, BlockDevice, Error, Volume, sd};
    use fm1_rticx::{
        rticx::asynchronous::{
            channel::{Receiver, Sender},
            make_channel,
        },
        time::{Clock, DeadlineClock, Timer5},
    };
    use heapless::String;
    use static_cell::ConstStaticCell;

    type Lcd = Mutex<NoopRawMutex, Display>;
    type Frame = Framebuffer<240, 240>;

    // Only this one bit crosses from the reader to the independent panel ISR.
    static SPI_FAILED: AtomicBool = AtomicBool::new(false);

    #[derive(Clone, Copy)]
    enum Request {
        Rescan,
        Reboot,
    }

    #[shared]
    struct Shared {}

    #[init]
    fn init() -> (Shared, TaskInits) {
        let mut board = Board::take().expect("CPU0 board");
        if board.panel.button().is_pressed() {
            enter_download_mode();
        }
        let power = board.take_power().expect("P33");
        let delay = DeadlineClock::start::<3>(board.timer2.into_alarm());
        let (requests, taps) = make_channel!(Request, 1);
        let display = board.display.init_with_clock(SpiClock::Div1).ok();
        (
            Shared {},
            TaskInits {
                panel: Panel {
                    timer: Clock::start(board.timers.with_panel_scan_rate()),
                    controls: board.panel.into_controls().into(),
                    exit: TapHold::new(2 * Timers::TICK_HZ),
                    requests,
                },
                reader: Reader {
                    display: display.map(Cpu0::from),
                    power: power.into(),
                    delay,
                    taps,
                },
            },
        )
    }

    #[post_init]
    fn start() {
        Reader::spawn(()).expect("one reader");
    }

    #[task(binds = TIMER5, priority = 2)]
    struct Panel {
        timer: Timer5,
        controls: Cpu0<Controls>,
        exit: TapHold,
        requests: Sender<'static, Request, 1>,
    }
    impl RticTask for Panel {
        fn exec(&mut self) {
            self.timer.on_interrupt();
            let mut leds = Leds::default();
            leds.set(Button::Play, SPI_FAILED.load(Relaxed));
            if let Some(scan) = self.controls.scan(&leds) {
                if self.exit.update_level(scan.is_down(Button::Play), ticks()) {
                    enter_download_mode();
                }
                if scan.released(Button::Play) {
                    let _ = self.requests.try_send(Request::Rescan);
                } else if scan.released(Button::Save) {
                    let _ = self.requests.try_send(Request::Reboot);
                }
            }
        }
    }

    #[task(binds = SPI1, priority = 2, init = generated)]
    struct SpiDone;
    impl RticTask for SpiDone {
        fn exec(&mut self) {
            on_spi1_interrupt();
        }
    }

    #[async_task(priority = 1)]
    struct Reader {
        display: Option<Cpu0<Display>>,
        power: Cpu0<Power>,
        delay: DeadlineClock,
        taps: Receiver<'static, Request, 1>,
    }
    impl RticAsyncTask for Reader {
        type SpawnInput = ();
        async fn exec(&mut self, (): ()) {
            if let Some(display) = self.display.take() {
                let _ = self.read_cards(display.into_inner()).await;
            }
            // Startup or a later SPI1 transfer failed. Do not attempt another
            // draw. TIMER5 still scans PLAY for the download shortcut.
            SPI_FAILED.store(true, Relaxed);
        }
    }

    impl Reader {
        async fn read_cards(&mut self, display: Display) -> Result<(), Error<sd::Error>> {
            static FRAME: ConstStaticCell<Frame> = ConstStaticCell::new(Frame::new());
            let lcd = Mutex::new(display);
            let mut screen = Screen {
                lcd: &lcd,
                frame: FRAME.take(),
            };
            loop {
                screen.clear("Starting card");
                screen.show().await?;
                let request = match session(&lcd, self.delay, &mut screen, &mut self.taps).await {
                    Ok(request) => request,
                    Err(error @ Error::Device(sd::Error::Spi(sd::BusError::Display(_)))) => {
                        return Err(error);
                    }
                    Err(error) => {
                        screen.clear("Card stopped");
                        screen.line(2, format_args!("{error:?}"));
                        screen.line(13, format_args!("PLAY: try again"));
                        screen.line(14, format_args!("SAVE: reboot"));
                        screen.show().await?;
                        self.taps.recv().await.expect("panel owns sender")
                    }
                };
                // The panel can interrupt a DMA transfer. Reboot here only
                // after the card has released SPI1 and the LCD has flushed.
                if matches!(request, Request::Reboot) {
                    self.power.reboot();
                }
            }
        }
    }

    /// Read the card until the next rescan or reboot request.
    async fn session(
        lcd: &Lcd,
        delay: DeadlineClock,
        screen: &mut Screen<'_>,
        taps: &mut Receiver<'static, Request, 1>,
    ) -> Result<Request, Error<sd::Error>> {
        let mut card = sd::open(lcd, delay).await.map_err(Error::Device)?;
        let blocks = card.blocks();
        screen.clear("microSD card");
        screen.line(
            2,
            format_args!("{} MiB, clock / {}", blocks / 2048, card.clock().divider()),
        );
        {
            // Borrow the card, so it is free for raw reads afterwards.
            let mut volume = Volume::mount(&mut card).await?;
            let mut root = volume.open_root();
            for row in 4..9 {
                let Some(entry) = volume.next_entry(&mut root).await? else {
                    break;
                };
                let mark = if entry.is_directory { "/" } else { "" };
                screen.line(row, format_args!("{}{mark}", entry.name.as_str()));
            }
        }

        let mut copies = [[0; BLOCK_SIZE]; 2];
        let (mut checked, mut read_cycles, mut painted) = (0_u32, 0_u64, cycles());
        loop {
            // Alternate between both ends of the card.
            let half = (checked / 2) % (blocks / 2);
            let block = if checked.is_multiple_of(2) {
                half
            } else {
                blocks - 1 - half
            };
            for copy in &mut copies {
                let start = cycles();
                card.read_block(block, copy).await.map_err(Error::Device)?;
                read_cycles += u64::from(cycles().wrapping_sub(start));
            }
            if copies[0] != copies[1] {
                return Err(Error::Device(sd::Error::BadCrc));
            }
            checked = checked.wrapping_add(1);
            if cycles().wrapping_sub(painted) >= Timers::CRYSTAL_HZ / 4 {
                let kib = u64::from(checked) * u64::from(Timers::CRYSTAL_HZ) / read_cycles;
                // A hard sector can have lowered the clock.
                screen.line(
                    2,
                    format_args!("{} MiB, clock / {} ", blocks / 2048, card.clock().divider()),
                );
                screen.line(10, format_args!("{checked} sectors OK"));
                screen.line(11, format_args!("{kib} KiB/s"));
                screen.line(13, format_args!("PLAY: start again"));
                screen.line(14, format_args!("SAVE: reboot"));
                screen.show().await?;
                painted = cycles();
                if let Ok(request) = taps.try_recv() {
                    return Ok(request);
                }
            }
        }
    }

    struct Screen<'a> {
        lcd: &'a Lcd,
        frame: &'static mut Frame,
    }

    impl Screen<'_> {
        fn clear(&mut self, title: &str) {
            let Ok(()) = self.frame.clear(Rgb565::BLACK);
            self.line(0, format_args!("{title}"));
        }

        fn line(&mut self, row: i32, args: core::fmt::Arguments<'_>) {
            // A label that does not fit keeps what was formatted before.
            let mut label = String::<96>::new();
            let _ = label.write_fmt(args);
            let label = label.get(..26).unwrap_or(&label);
            let style = MonoTextStyleBuilder::new()
                .font(&FONT_9X15_BOLD)
                .text_color(Rgb565::WHITE)
                .background_color(Rgb565::BLACK)
                .build();
            let at = Point::new(3, row * 16 + 4);
            let Ok(_) = Text::with_baseline(label, at, style, Baseline::Top).draw(self.frame);
        }

        async fn show(&mut self) -> Result<(), Error<sd::Error>> {
            let mut lcd = self.lcd.lock().await;
            lcd.write_framebuffer_buffered(0, 0, self.frame)
                .and_then(|()| lcd.flush())
                .map_err(|error| Error::Device(sd::Error::Spi(sd::BusError::Display(error))))
        }
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    fm1::enter_download_mode()
}
