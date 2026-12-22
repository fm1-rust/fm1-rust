use super::{std::vec, *};
extern crate alloc;
use alloc::{sync::Arc, task::Wake};
use core::{
    pin::pin,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, Waker},
};
use display::{
    Display, SpiClock,
    sd::{Clock, Error, ReadError, SdSpi},
};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embedded_hal_async::{
    delay::DelayNs,
    spi::{Operation, SpiDevice},
};

const CON: usize = 0x11d00;
const BAUD: usize = 0x11d04;
const RECEIVE: u32 = 1 << 12;
const CS: u32 = 1 << 7;
const DC: u32 = 1 << 8;
const CLOCK: u32 = 1 << 9;

/// What the card's side of the bus has seen, and what it answers.
#[derive(Default)]
pub(super) struct Card {
    selected: Vec<u8>,
    deselected: Vec<u8>,
    answers: VecDeque<u8>,
    last_sent: u8,
    // Withhold DONE only for the idle byte after deselecting the card.
    stall_release: bool,
    pending: Option<CardDma>,
    bauds: Vec<u32>,
}

// Snapshot the transaction at CNT. A late completion can arrive after
// SPI1 has been disabled and the card deselected.
struct CardDma {
    baud: u32,
    repeat: Option<u8>,
}

impl Card {
    fn exchange(&mut self, out: u8, baud: u32) -> u8 {
        self.bauds.push(baud);
        self.selected.push(out);
        self.answers.pop_front().unwrap_or(0xff)
    }
}

impl Chip {
    /// SPI1 has separate data lines only while it talks to the card.
    pub(super) fn card_session(&self) -> bool {
        self.regs.get(&CON).is_some_and(|con| con & 8 != 0)
    }

    fn card_selected(&self) -> bool {
        let port = |offset| {
            self.regs
                .get(&PC.wrapping_add(offset))
                .copied()
                .unwrap_or_default()
        };
        assert_ne!(port(DIR) & DC, 0, "D/C drives against the card");
        assert_ne!(port(DIE) & port(PU) & DC, 0, "card output is not readable");
        assert_eq!(port(PD) & DC, 0);
        assert_ne!(port(HD) & CLOCK, 0);
        port(OUT) & CS != 0
    }

    pub(super) fn stall_release(&self) -> bool {
        self.card.stall_release && !self.card.selected.is_empty() && !self.card_selected()
    }

    pub(super) fn card_byte(&mut self, value: u32) -> u32 {
        assert_eq!(self.regs[&CON] & RECEIVE, 0);
        let out = u8::try_from(value).expect("8-bit SPI word");
        self.card.last_sent = out;
        if self.card_selected() {
            self.card.exchange(out, self.regs[&BAUD]).into()
        } else {
            self.card.bauds.push(self.regs[&BAUD]);
            self.card.deselected.push(out);
            0xff
        }
    }

    pub(super) fn start_card_dma(&mut self) {
        assert!(self.card_selected());
        let pending = CardDma {
            baud: self.regs[&BAUD],
            // SPI1 repeats the last byte sent by the CPU during a DMA read.
            repeat: (self.regs[&CON] & RECEIVE != 0).then_some(self.card.last_sent),
        };
        assert!(self.card.pending.replace(pending).is_none());
    }

    /// # Safety
    /// Hold DISPLAY. Pass the published strip and its exact armed length
    /// while the fixture has exclusive DMA access, even after a timeout.
    /// The strip must be writable for RX and initialized for TX.
    pub(super) unsafe fn card_dma(&mut self, ptr: *const u8, len: usize) -> bool {
        let Some(pending) = self.card.pending.take() else {
            return false;
        };
        assert!(ptr.addr().is_multiple_of(4) && len.is_multiple_of(4));
        for i in 0..len {
            let at = ptr.wrapping_add(i).cast_mut();
            if let Some(out) = pending.repeat {
                let word = self.card.exchange(out, pending.baud);
                // SAFETY: This RX byte is within the writable range protected
                // by the caller's lock. No driver code runs during completion.
                unsafe { at.write(word) };
            } else {
                // SAFETY: The armed TX bytes are initialized, i is below len,
                // and the same lock still excludes staging another strip.
                let word = unsafe { at.read() };
                self.card.exchange(word, pending.baud);
            }
        }
        true
    }
}

/// Time passes whenever the fixture's TIMER4 is read.
#[derive(Clone, Copy)]
struct NoDelay;
impl DelayNs for NoDelay {
    async fn delay_ns(&mut self, _: u32) {}
}

/// Never fires, so only the transfer itself can finish a wait.
struct Forever;
impl DelayNs for Forever {
    async fn delay_ns(&mut self, _: u32) {
        core::future::pending().await
    }
}

fn poll_once<T>(future: impl Future<Output = T>) -> Poll<T> {
    pin!(future).poll(&mut Context::from_waker(Waker::noop()))
}

fn ready<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    for _ in 0..10_000 {
        if let Poll::Ready(value) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            return value;
        }
    }
    unreachable!("transaction never finished");
}

type Lcd = Mutex<NoopRawMutex, Display>;

fn lcd() -> Lcd {
    lcd_at(SpiClock::Div1)
}

fn lcd_at(clock: SpiClock) -> Lcd {
    let lcd = display_port().init_with_clock(clock).expect("working SPI");
    CHIP.with_borrow_mut(|chip| {
        chip.card = Card::default();
        chip.transfers.clear();
    });
    Mutex::new(lcd)
}

fn card<T>(f: impl FnOnce(&mut Card) -> T) -> T {
    CHIP.with_borrow_mut(|chip| f(&mut chip.card))
}

/// The panel has SPI1 back, deselected, with D/C at the card's idle level.
fn assert_panel_owns_the_bus() {
    assert_panel_owns_the_bus_at(SpiClock::Div1);
}

fn assert_panel_owns_the_bus_at(clock: SpiClock) {
    assert_eq!(read(CON), 0x0021);
    CHIP.with_borrow(|chip| assert_eq!(chip.regs[&BAUD], clock as u32));
    assert_eq!(read(PC + OUT) & (CS | DC), CS | DC);
    assert_eq!(read(PC + DIR) & (CS | DC), 0);
    assert_eq!(read(PC + HD) & CLOCK, 0);
}

#[test]
fn startup_resets_the_card_before_the_panel_is_addressed() {
    let _display = DISPLAY.lock().expect("exclusive display");
    // Answer the second CMD0.
    let silence = core::iter::repeat_n(0xff, 1 + 16 + 7);
    card(|card| card.answers = silence.chain([0x01]).collect());
    drop(display_port().init().expect("working SPI"));
    card(|card| {
        // 74 clocks while deselected, and one byte on release.
        assert_eq!(card.deselected, [0xff; 11]);
        let cmd0 = [0x40, 0, 0, 0, 0, 0x95];
        assert_eq!(card.selected[0], 0xff); // The card is not busy.
        assert_eq!(card.selected[1..7], cmd0);
        assert_eq!(card.selected[17..23], cmd0);
        assert_eq!(card.selected.len(), 25);
        assert!(card.bauds.iter().all(|baud| *baud == 164));
    });
    CHIP.with_borrow(|chip| {
        // The NOP precedes the session. The panel's own reset follows it.
        assert_eq!(chip.transfers[..2], [(false, vec![0]), (false, vec![1])]);
    });
}

#[test]
fn startup_does_not_reset_a_card_that_is_programming() {
    let _display = DISPLAY.lock().expect("exclusive display");
    // The block finishes after a while.
    card(|card| card.answers = core::iter::repeat_n(0, 20).collect());
    drop(display_port().init().expect("working SPI"));
    card(|card| {
        assert!(card.selected[..21].iter().all(|word| *word == 0xff));
        assert_eq!(card.selected[21..27], [0x40, 0, 0, 0, 0, 0x95]);
        *card = Card::default();
    });

    // It never does. The panel still starts.
    card(|card| card.answers = core::iter::repeat_n(0, 10_000).collect());
    drop(display_port().init().expect("working SPI"));
    card(|card| assert!(card.selected.iter().all(|word| *word == 0xff)));
    assert_panel_owns_the_bus_at(SpiClock::Div5);
}

#[test]
fn the_panel_gets_its_own_clock_back() {
    let _display = DISPLAY.lock().expect("exclusive display");
    for clock in [SpiClock::Div5, SpiClock::Div1] {
        let lcd = lcd_at(clock);
        let mut spi = SdSpi::new(&lcd, NoDelay);
        ready(spi.read(&mut [0; 4])).expect("transaction");
        assert_panel_owns_the_bus_at(clock);
    }
}

#[derive(Default)]
struct Wakes(AtomicU32);
impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Relaxed);
    }
}

#[test]
fn pixels_from_a_blocking_write_wake_the_waiting_transaction() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    ready(lcd.lock())
        .write_rect_buffered(0, 0, 1, 1, &[0xab, 0xcd])
        .expect("pixels");
    CHIP.with_borrow_mut(|chip| chip.dma_stuck = true);
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let mut cx = Context::from_waker(&waker);
    let mut spi = SdSpi::new(&lcd, Forever);
    let mut received = [0xff; 4];
    let mut read = pin!(spi.read(&mut received));
    assert!(read.as_mut().poll(&mut cx).is_pending());
    CHIP.with_borrow_mut(|chip| chip.dma_stuck = false);
    display::on_spi1_interrupt();
    assert_eq!(wakes.0.load(Relaxed), 1);
    assert_eq!(read.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
}

#[test]
fn a_card_sees_only_idle_bytes_while_dma_receives() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    spi.set_clock(Clock::DATA[3]);
    let command = [0x51, 0, 0, 0x20, 0, 0xb1];
    // Cross the DMA chunk size and end off a word boundary.
    let answer: Vec<u8> = (0..1031_u32).map(|i| i.to_le_bytes()[0] ^ 0x5a).collect();
    card(|card| {
        card.answers = core::iter::repeat_n(0xff, command.len())
            .chain(answer.iter().copied())
            .collect();
    });
    let mut received = vec![0xff; answer.len()];
    ready(spi.transaction(&mut [
        Operation::Write(&command),
        Operation::TransferInPlace(&mut received),
    ]))
    .expect("transaction");
    assert_eq!(received, answer);
    card(|card| {
        assert_eq!(card.selected[..6], command);
        assert_eq!(card.selected.len(), 6 + answer.len());
        assert!(card.selected[6..].iter().all(|word| *word == 0xff));
        assert_eq!(card.deselected, [0xff]);
        assert!(card.bauds.iter().all(|baud| *baud == 5));
    });
    // The panel saw one NOP and no pixels.
    CHIP.with_borrow(|chip| assert_eq!(chip.transfers, [(false, vec![0])]));
    assert_panel_owns_the_bus();
}

#[test]
fn a_block_may_start_late_while_the_card_stays_selected() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    spi.set_clock(Clock::DATA[4]);
    let command = [0x51, 0, 0, 0x20, 0, 0xb1];
    let data: Vec<u8> = (0..512_u32).map(|i| i.to_le_bytes()[0] ^ 0xa5).collect();
    // Every position in a chunk, and far beyond one.
    for idle in (0..66).chain([2_000]) {
        card(|card| {
            card.selected.clear();
            card.deselected.clear();
            card.answers = core::iter::repeat_n(0xff, command.len() + 1)
                .chain([0])
                .chain(core::iter::repeat_n(0xff, idle))
                .chain([0xfe])
                .chain(data.iter().copied())
                .chain([0x12, 0x34])
                .collect();
        });
        let mut block = [0; 512];
        assert_eq!(ready(spi.read_block(&command, &mut block)), Ok(0x1234));
        assert_eq!(block.to_vec(), data);
        card(|card| {
            assert!(card.answers.is_empty());
            assert_eq!(card.selected[..6], command);
            // Nothing past the CRC, and one byte on release.
            assert_eq!(card.selected.len(), 6 + 2 + idle + 1 + 512 + 2);
            assert!(card.selected[6..].iter().all(|word| *word == 0xff));
            assert_eq!(card.deselected, [0xff]);
        });
        assert_panel_owns_the_bus();
    }
}

#[test]
fn a_read_reports_why_there_is_no_block() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    let command = [0x51, 0, 0, 0, 0, 0x55];
    let mut block = [0; 512];
    for (answer, error) in [
        (vec![], ReadError::Timeout),
        // The last byte a response can come in, and the one after.
        (
            [vec![0xff; 8], vec![0x05]].concat(),
            ReadError::Rejected(0x05),
        ),
        ([vec![0xff; 9], vec![0x05]].concat(), ReadError::Timeout),
        (vec![0x05], ReadError::Rejected(0x05)),
        (vec![0x00], ReadError::Timeout),
        (vec![0x00, 0xff, 0x08], ReadError::Rejected(0x08)),
    ] {
        card(|card| {
            card.answers = core::iter::repeat_n(0xff, command.len())
                .chain(answer)
                .collect();
        });
        assert_eq!(ready(spi.read_block(&command, &mut block)), Err(error));
        assert_panel_owns_the_bus();
    }
}

#[test]
fn every_operation_keeps_its_bytes_and_order() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    let block: Vec<u8> = (0..515_u32).map(|i| i.to_le_bytes()[0]).collect();
    let (mut short, mut read, mut in_place) = ([0; 3], [0; 40], [1, 2]);
    card(|card| {
        card.answers = core::iter::repeat_n(0xff, block.len())
            .chain(0..45)
            .collect();
    });
    ready(spi.transaction(&mut [
        Operation::Write(&block),
        Operation::Transfer(&mut short, &[7]),
        Operation::DelayNs(1),
        Operation::Read(&mut read),
        Operation::TransferInPlace(&mut in_place),
    ]))
    .expect("transaction");
    assert_eq!(short, [0, 1, 2]);
    assert_eq!(read.to_vec(), (3..43).collect::<Vec<u8>>());
    assert_eq!(in_place, [43, 44]);
    card(|card| {
        assert_eq!(card.selected[..515], block);
        assert_eq!(card.selected[515..518], [7, 0xff, 0xff]);
        assert!(card.selected[518..558].iter().all(|word| *word == 0xff));
        assert_eq!(card.selected[558..], [1, 2]);
    });
    assert_panel_owns_the_bus();
}

#[test]
fn a_transaction_waits_for_pixels_and_returns_the_bus_when_cancelled() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    ready(lcd.lock())
        .write_rect_buffered(0, 0, 1, 1, &[0xab, 0xcd])
        .expect("pixels");
    CHIP.with_borrow_mut(|chip| chip.hold_irq_dma = true);
    let mut spi = SdSpi::new(&lcd, Forever);
    let mut received = [0xff; 64];
    {
        let mut operations = [Operation::Read(&mut received)];
        let mut read = pin!(spi.transaction(&mut operations));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(read.as_mut().poll(&mut cx).is_pending());
        // The pixels went out before the card was selected.
        CHIP.with_borrow(|chip| {
            assert!(chip.transfers.contains(&(true, vec![0xab, 0xcd])));
        });
        // The card keeps the display until its transaction ends.
        assert!(poll_once(lcd.lock()).is_pending());
        CHIP.with_borrow_mut(|chip| {
            assert!(chip.dma.is_some());
            chip.dma_stuck = false;
        });
    }
    CHIP.with_borrow(|chip| assert!(chip.dma.is_none()));
    assert_eq!(read(CON) & (1 << 13), 0);
    assert_panel_owns_the_bus();
    ready(lcd.lock())
        .write_rect(0, 0, 1, 1, &[1, 2])
        .expect("the panel still draws");
}

#[test]
fn waking_ends_an_open_transfer_and_waits_for_the_card() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    spi.set_clock(Clock::DATA[0]);
    // Busy for three bytes after CMD12 and its response window.
    card(|card| {
        card.answers = core::iter::repeat_n(0xff, 515 + 6 + 8)
            .chain([0, 0, 0])
            .collect();
    });
    ready(spi.wake()).expect("card idle");
    card(|card| {
        assert_eq!(card.deselected, [0xff; 11]);
        let (block, rest) = card.selected.split_at(515);
        assert!(block.iter().all(|word| *word == 0xff));
        assert_eq!(rest[..6], [0x4c, 0, 0, 0, 0, 0x61]);
        assert!(rest[6..18].iter().all(|word| *word == 0xff));
        assert_eq!(rest[18], 0xfd);
        assert!(rest[19..].iter().all(|word| *word == 0xff));
        assert!(card.bauds.iter().all(|baud| *baud == 164));
    });
    assert_panel_owns_the_bus();

    // A card that never finishes must not be reset.
    card(|card| {
        card.selected.clear();
        card.answers = core::iter::repeat_n(0, 10_000).collect();
    });
    assert_eq!(ready(spi.wake()), Err(Error::Busy));
    card(|card| assert!(!card.selected.contains(&0xfd)));
    assert_panel_owns_the_bus();
}

#[test]
fn a_stalled_transfer_reports_the_display_error() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    CHIP.with_borrow_mut(|chip| chip.hold_irq_dma = true);
    let mut received = [0xff; 64];
    let stalled = Err(Error::Display(display::Error::Timeout));
    // The priming byte is idle. The late DMA payload is distinguishable
    // from the caller's buffer.
    card(|card| card.answers = core::iter::once(0xff).chain([0xa5; 63]).collect());
    assert_eq!(ready(spi.read(&mut received)), stalled);
    assert_eq!(read(CON) & 1, 0);
    assert_ne!(read(PC + DIR) & DC, 0);
    assert_eq!(read(PC + OUT) & CS, 0);
    // A late completion writes only to the reserved strip. It cannot
    // make the timed-out transfer reusable.
    CHIP.with_borrow_mut(|chip| {
        assert!(chip.dma.is_some());
        chip.complete_spi_dma();
    });
    assert_eq!(received, [0xff; 64]);
    assert_eq!(ready(spi.read(&mut received)), stalled);
    assert_eq!(
        ready(lcd.lock()).flush(),
        Err(display::Error::Timeout),
        "the panel shares the failure"
    );
}

#[test]
fn forgotten_rx_cannot_leave_a_working_display_in_card_mode() {
    #![forbid(unsafe_code)]
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    // Start with a visible panel so flush need not send DISPON.
    ready(lcd.lock())
        .write_rect(0, 0, 1, 1, &[0, 0])
        .expect("first frame");
    CHIP.with_borrow_mut(|chip| chip.hold_irq_dma = true);
    let mut received = [0; 65];
    {
        let mut spi = SdSpi::new(&lcd, Forever);
        let mut pending = alloc::boxed::Box::pin(spi.read(&mut received));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(pending.as_mut().poll(&mut cx).is_pending());
        assert!(CHIP.with_borrow(|chip| chip.dma.is_some()));
        core::mem::forget(pending);
    }
    let mut panel = lcd.into_inner();
    CHIP.with_borrow_mut(|chip| {
        chip.hold_irq_dma = false;
        chip.dma_stuck = false;
    });
    assert_eq!(panel.flush(), Err(display::Error::Timeout));
    CHIP.with_borrow_mut(|chip| chip.complete_spi_dma());
    assert_eq!(panel.fill_rect(0, 0, 1, 1, 0), Err(display::Error::Timeout));
    assert_ne!(read(PC + DIR) & DC, 0);
}

#[test]
fn release_timeout_reaches_the_transaction_that_failed() {
    #![forbid(unsafe_code)]
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    card(|card| card.stall_release = true);
    let result = ready(spi.read(&mut [0; 4]));
    let next = ready(lcd.lock()).flush();
    assert_ne!(read(PC + DIR) & DC, 0);
    assert_eq!(read(PC + OUT) & CS, 0);
    assert_eq!(read(CON) & (1 | (1 << 13)), 0);
    assert_eq!(next, Err(display::Error::Timeout));
    assert_eq!(result, Err(Error::Display(display::Error::Timeout)));
}

#[test]
fn release_failure_wins_over_rejected_read() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    card(|card| {
        card.stall_release = true;
        card.answers = core::iter::repeat_n(0xff, 6).chain([0x04]).collect();
    });
    let result = ready(spi.read_block(&[0x51, 0, 0, 0, 0, 0x55], &mut [0; 512]));
    assert_eq!(ready(lcd.lock()).flush(), Err(display::Error::Timeout));
    assert_ne!(read(PC + DIR) & DC, 0);
    assert_eq!(read(PC + OUT) & CS, 0);
    assert_eq!(
        result,
        Err(ReadError::Bus(Error::Display(display::Error::Timeout)))
    );
}

#[test]
fn release_failure_wins_over_busy_card() {
    let _display = DISPLAY.lock().expect("exclusive display");
    let lcd = lcd();
    let mut spi = SdSpi::new(&lcd, NoDelay);
    card(|card| {
        card.stall_release = true;
        card.answers = core::iter::repeat_n(0, 10_000).collect();
    });
    let result = ready(spi.wake());
    card(|card| assert!(card.selected.len() > 515));
    assert_eq!(ready(lcd.lock()).flush(), Err(display::Error::Timeout));
    assert_eq!(result, Err(Error::Display(display::Error::Timeout)));
}
