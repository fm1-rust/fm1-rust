extern crate std;
use self::std::{cell::RefCell, vec::Vec};
use super::*;
use crate::{Board, registers, time};

// Independent UART1 map for the host fixture. CON and HRXCNT are
// accessed as full bus words, even though only the low half is defined.
const CON: usize = 0x12100;
const RX_START: usize = 0x1211c;
const RX_END: usize = 0x12120;
const RX_COUNT: usize = 0x12124;
const HRXCNT: usize = 0x12128;

struct Uart {
    enabled: bool,
    ring: [u8; 256],
    write: u8,
    since: u32,
    timeout: bool,
    clear_on_poll: bool,
    latched: Option<u32>,
    acknowledged: bool,
    during_copy: Vec<u8>,
}
impl Uart {
    const fn new() -> Self {
        Self {
            enabled: false,
            ring: [0; 256],
            write: 0,
            since: 0,
            timeout: false,
            clear_on_poll: false,
            latched: None,
            acknowledged: false,
            during_copy: Vec::new(),
        }
    }
    fn push(&mut self, bytes: &[u8]) {
        assert!(self.enabled);
        for &b in bytes {
            self.ring[usize::from(self.write)] = b;
            self.write = self.write.wrapping_add(1);
            self.since = self.since.wrapping_add(1);
        }
    }
}
std::thread_local! { static UART: RefCell<Uart> = const { RefCell::new(Uart::new()) }; }

pub(super) fn address() -> u32 {
    0x01c4_f000
}
pub(super) fn write(addr: usize, value: u32) {
    UART.with_borrow_mut(|u| match (addr, value) {
        (CON, 0x3400) => u.enabled = false,
        (0x12104, 0) | (0x12108, 383) | (0x12110, 60_000) => assert!(!u.enabled),
        // Reprogramming RXSADR rewinds the hardware cursor. It does
        // not erase the stale contents of the permanent SRAM ring.
        (RX_START, 0x01c4_f000) => {
            assert!(!u.enabled);
            u.write = 0;
        }
        (RX_END, 0x01c4_f100) | (RX_COUNT, 8) => assert!(!u.enabled),
        (CON, 0x14c0) => {
            assert!(!u.enabled);
            u.since = 0;
            u.timeout = false;
            u.latched = None;
            u.acknowledged = false;
        }
        (CON, 0x41) => u.enabled = true,
        (CON, 0xc1) => {
            assert!(u.timeout || u.since >= WATERMARK);
            assert!(u.latched.replace(core::mem::take(&mut u.since)).is_none());
        }
        (CON, 0x1441) => {
            assert!(u.latched.is_some());
            u.timeout = false;
            u.acknowledged = true;
        }
        _ => unreachable!("unexpected UART write"),
    });
    registers::write(addr, value);
}
pub(super) fn read(addr: usize) -> u32 {
    UART.with_borrow_mut(|u| match addr {
        CON => {
            assert!(u.enabled);
            let flags = (u32::from(u.since >= WATERMARK) << 14) | (u32::from(u.timeout) << 11);
            if core::mem::take(&mut u.clear_on_poll) {
                u.timeout = false;
            }
            0x41 | flags
        }
        HRXCNT => {
            assert!(core::mem::take(&mut u.acknowledged));
            u.latched.take().expect("count latched before ACK") | 0xffff_0000
        }
        _ => unreachable!("unexpected UART read"),
    })
}
pub(super) fn byte(cursor: u8) -> u8 {
    UART.with_borrow_mut(|u| {
        let byte = u.ring[usize::from(cursor)];
        if !u.during_copy.is_empty() {
            let incoming = core::mem::take(&mut u.during_copy);
            u.push(&incoming);
        }
        byte
    })
}
fn burst(bytes: &[u8]) {
    UART.with_borrow_mut(|u| {
        u.push(bytes);
        u.timeout = true;
    });
}

#[test]
fn capture_rechecks_pending_and_masks_the_latched_count() {
    let mut rx = Board::init().trs_midi.into_rx();
    let mut out = [0; 8];
    burst(&[1, 2]);
    UART.with_borrow_mut(|u| u.clear_on_poll = true);
    assert_eq!(rx.try_read(&mut out), Ok(0));
    burst(&[3]);
    assert_eq!(rx.try_read(&mut out), Ok(3));
    assert_eq!(out[..3], [1, 2, 3]);
    UART.with_borrow_mut(|u| u.push(&[0; 8]));
    assert_eq!(rx.try_read(&mut out), Ok(8));
    assert_eq!(out, [0; 8]);
    assert_eq!(rx.try_read(&mut out), Ok(0));
}

#[test]
fn only_starting_rx_changes_retained_settings_and_drop_disables_it() {
    use registers::{DIE, DIR, PD, PH, PU, read, write};
    UART.with_borrow_mut(|u| u.enabled = true);
    burst(&[0xff; 8]);
    write(CON, 0x41);
    write(CON + 4, u32::MAX);
    write(RX_START, 0x01c0_4000);
    write(0x10010, 0x55);
    write(0x51024, 0xff00_00ff);
    write(0x51028, u32::MAX);
    let board = Board::init();
    assert_eq!((read(CON), read(RX_START)), (0x41, 0x01c0_4000));
    let mut rx = board.trs_midi.into_rx();
    assert_eq!(
        (read(RX_START), read(RX_END), read(RX_COUNT)),
        (0x01c4_f000, 0x01c4_f100, 8)
    );
    assert_eq!((read(CON), read(CON + 8)), (0x41, 383));
    assert_eq!((read(CON + 4), read(CON + 0x10)), (0, 60_000));
    assert_eq!((read(0x10010), read(0x51024)), (0x455, 0xff00_31ff));
    assert_eq!(read(0x51028), 0xffff_ff5f);
    assert_ne!(
        read(PH + DIE) & read(PH + DIR) & read(PH + PU) & (1 << 8),
        0
    );
    assert_eq!(read(PH + PD) & (1 << 8), 0);
    assert_eq!(serial::Read::read(&mut rx), Err(nb::Error::WouldBlock));
    drop(rx);
    assert_eq!(read(CON), 0x3400);
    UART.with_borrow(|u| assert!(!u.enabled));
}

#[test]
fn forgetting_the_reader_leaves_dma_running_in_its_reserved_ring() {
    let rx = Board::init().trs_midi.into_rx();
    core::mem::forget(rx);
    burst(&[0xf8; 257]);
    UART.with_borrow(|u| assert_eq!(u.write, 1));
    assert_eq!(registers::read(RX_START), address());
    assert_eq!(registers::read(RX_END), 0x01c4_f100);
}

#[test]
fn bytes_remain_in_wire_order_across_repeated_ring_wraps() {
    let mut rx = Board::init().trs_midi.into_rx();
    let alphabet: Vec<_> = (0..=255u8).cycle().take(513).collect();
    let mut output = Vec::new();
    let mut small = [0; 9];
    for batch in alphabet.chunks(37) {
        burst(batch);
        assert_eq!(rx.try_read(&mut []), Ok(0));
        loop {
            let n = rx.try_read(&mut small).expect("timely reads");
            if n == 0 {
                break;
            }
            output.extend_from_slice(&small[..n]);
        }
    }
    assert_eq!(output, alphabet);
    UART.with_borrow_mut(|u| u.push(&[0x80, 60, 0]));
    assert_eq!(rx.try_read(&mut small), Ok(0));
    UART.with_borrow_mut(|u| u.timeout = true);
    assert_eq!(rx.try_read(&mut small), Ok(3));
    assert_eq!(&small[..3], &[0x80, 60, 0]);
}

#[test]
fn watermark_during_staging_is_available_on_the_next_read() {
    let mut rx = Board::init().trs_midi.into_rx();
    burst(&[0x90, 60, 100]);
    UART.with_borrow_mut(|u| u.during_copy.extend_from_slice(&[0xf8; 8]));
    let mut out = [0; 32];
    assert_eq!(rx.try_read(&mut out), Ok(3));
    assert_eq!(out[..3], [0x90, 60, 100]);
    assert_eq!(rx.try_read(&mut out), Ok(8));
    assert_eq!(out[..8], [0xf8; 8]);
    assert_eq!(rx.try_read(&mut out), Ok(0));
}

#[test]
fn full_backlog_budget_leaves_room_for_seven_unreported_bytes() {
    let mut rx = Board::init().trs_midi.into_rx();
    // The first 249 bytes are counted. Seven more may arrive during
    // staging without reaching the eight-byte watermark. The oldest
    // unread byte still survives in the now completely full ring.
    let input: Vec<_> = (0..=255u8).collect();
    burst(&input[..249]);
    UART.with_borrow_mut(|u| u.during_copy.extend_from_slice(&input[249..]));
    let mut out = [0; 256];
    assert_eq!(rx.try_read(&mut out), Ok(32));
    UART.with_borrow_mut(|u| u.timeout = true);
    for chunk in out[32..].chunks_mut(32) {
        assert_eq!(rx.try_read(chunk), Ok(32));
    }
    assert_eq!(out.as_slice(), input);
    assert_eq!(rx.try_read(&mut out), Ok(0));
}

fn expect_gap(rx: &mut TrsMidiRx) {
    let mut out = [0xaa; 40];
    assert_eq!(rx.try_read(&mut out), Err(RxError::Overrun));
    assert_eq!(out, [0xaa; 40]);
    assert_eq!(rx.try_read(&mut out), Ok(0));
    burst(&[0xfd]);
    assert_eq!(serial::Read::read(rx), Ok(0xfd));
}

#[test]
fn overrun_before_or_during_copy_discards_the_whole_batch() {
    let mut rx = Board::init().trs_midi.into_rx();
    burst(&[4; 250]);
    expect_gap(&mut rx);

    // With 242 bytes queued, another eight cross the conservative
    // limit. With 249 queued they overwrite the original cursor. A
    // whole extra turn also overwrites the rest of the staged batch.
    for (queued, arrival) in [(242, 8), (249, 8), (240, 256)] {
        burst(&[4; 249][..queued]);
        UART.with_borrow_mut(|u| u.during_copy.extend_from_slice(&[5; 256][..arrival]));
        expect_gap(&mut rx);
    }
}

#[test]
fn ambiguous_counts_after_delayed_service_restart_the_ring() {
    let mut rx = Board::init().trs_midi.into_rx();
    // A watermark with a count below eight signals an ambiguous count.
    // A complete turn plus eight can look like a valid batch.
    UART.with_borrow_mut(|u| u.since = 65_536 + 7);
    expect_gap(&mut rx);
    UART.with_borrow_mut(|u| u.since = 65_536 + 8);
    rx.checked.cycles = time::cycles().wrapping_sub(21 * time::Timers::CRYSTAL_HZ);
    expect_gap(&mut rx);

    // TIMER4 can also wrap while the task is away. The coarse clock
    // must reject the same apparently plausible count independently.
    UART.with_borrow_mut(|u| u.since = 65_536 + 8);
    rx.checked.ticks = time::ticks().wrapping_sub(180 * time::Timers::TICK_HZ);
    expect_gap(&mut rx);

    // A timeout alone after a long idle still reports a short message.
    rx.checked.ticks = time::ticks().wrapping_sub(180 * time::Timers::TICK_HZ);
    burst(&[0xf8]);
    assert_eq!(serial::Read::read(&mut rx), Ok(0xf8));
}

#[cfg(feature = "embedded-io")]
#[test]
fn blocking_adapter_reports_readiness() {
    use embedded_io::{Read, ReadReady};
    let mut rx = Board::init().trs_midi.into_rx();
    let mut small = [0; 9];
    let mut reader = rx.blocking();
    assert_eq!(reader.read_ready(), Ok(false));
    assert_eq!(reader.read(&mut []), Ok(0));
    burst(&[0xfe]);
    assert_eq!(reader.read_ready(), Ok(true));
    assert_eq!(reader.read(&mut small), Ok(1));
    assert_eq!(small[0], 0xfe);
}

#[cfg(feature = "midly")]
#[test]
fn midi_parser_discards_running_status_after_overrun() {
    use midly::live::LiveEvent;
    let mut rx = Board::init().trs_midi.into_rx().into_midly();
    burst(&[0x90, 60]);
    assert_eq!(rx.read_events(|_| unreachable!()), Ok(2));
    burst(&[0; 256]);
    assert_eq!(rx.read_events(|_| unreachable!()), Err(RxError::Overrun));
    burst(&[100, 61, 100, 0x91, 64, 42]);
    let mut notes = 0u32;
    rx.read_events(|event| {
        assert!(matches!(
            event,
            LiveEvent::Midi {
                channel,
                message: midly::MidiMessage::NoteOn { key, vel },
            } if (channel.as_int(), key.as_int(), vel.as_int()) == (1, 64, 42)
        ));
        notes = notes.wrapping_add(1);
    })
    .expect("resynchronized");
    assert_eq!(notes, 1);
}
