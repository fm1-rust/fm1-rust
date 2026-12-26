//! Keep services alive across USB0 driver replacements without an idle poll.
//! Exercise the real SET_CONFIGURATION handler, session allocation, service
//! parsers, and install check. The bus model completes control operations
//! and can leave EP1 busy. No interrupts, flash, or DMA run in these proofs.
#![expect(dead_code, reason = "Kani selects the hardware stubs by name.")]

use super::{controller as hw, fixtures::device, update::FirmwareUpdate, *};
use crate::Board;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

const START: [EventPacket; 2] = [[4, 0xf0, 0x22, 0x24], [7, 0x35, 0x7f, 0xf7]];
const LOG: [EventPacket; 1] = [[7, 0xf0, 0x7d, 0xf7]];
const QUERY: [EventPacket; 4] = [
    [4, 0xf0, 0, 0x32],
    [4, 0x45, 0, 0],
    [4, 0, 0x40, 0x7f],
    [5, 0xf7, 0, 0],
];

static BUSY: AtomicBool = AtomicBool::new(true);
static OFFERED: AtomicBool = AtomicBool::new(false);

fn read(addr: usize) -> u32 {
    u32::from(addr == 0x13e08) // P33 busy during board startup.
}

fn write(_: usize, _: u32) {}

fn read_sie(reg: u8) -> hw::Result<u8> {
    Ok(match reg {
        CSR0 => 1, // SETUP ready
        hw::COUNT => 8,
        _ => 0,
    })
}

fn write_sie(_: u8, _: u8) -> hw::Result<()> {
    Ok(())
}

// Only the offer and retry matter here. The 41-byte identity needs 14
// USB-MIDI event packets. Omit the constant payload's encoding loops.
fn identity(out: &mut PacketBuffer) -> &[EventPacket] {
    &out[..14]
}

// Hold the wire contents constant, but let the production service queue,
// retry and discard the snapshot. This is the empty log's two-packet reply.
fn snapshot(_: &mut UsbLog) -> heapless::Vec<EventPacket, MAX_EVENTS> {
    let mut packets = heapless::Vec::new();
    packets.push([4, 0xf0, 0x7d, 1]).expect("header");
    packets.push([5, 0xf7, 0, 0]).expect("end");
    packets
}

// All control transfers in this model are SET_CONFIGURATION(1). Leave
// descriptor generation and unrelated EP0 requests to the host tests.
fn setup_reply(_: &mut MidiDevice, setup: [u8; 8]) -> Reply {
    assert_eq!(setup, [0, 9, 1, 0, 0, 0, 0, 0]);
    Reply::Configure(true)
}

fn send(_: &mut hw::Buffers, packets: &[EventPacket]) -> hw::Result<usize> {
    assert!(!packets.is_empty());
    OFFERED.store(true, Relaxed);
    Ok(if BUSY.load(Relaxed) { 0 } else { packets.len() })
}

fn configure(mut midi: MidiDevice) -> MidiDevice {
    hw::publish(
        &mut midi.buffers,
        hw::Endpoint::Control,
        &[0, 9, 1, 0, 0, 0, 0, 0],
    );
    midi.endpoint_zero(0).expect("SET_CONFIGURATION");
    assert!(midi.session().is_some());
    midi
}

fn first() -> (Board, MidiDevice) {
    let board = Board::init();
    // Choose any starting epoch. Each trace advances a few times, enough
    // to cross zero but never a full 2^32 generations with state retained.
    EPOCH.store(kani::any(), Relaxed);
    let mut midi = configure(device(board.take_usb().expect("idle")));
    // An epoch allocated on resume must also advance the sequence seen
    // by the next device. Otherwise a replacement can reuse that epoch.
    if kani::any() {
        midi.suspend(true).expect("sleep before request");
        midi.suspend(false).expect("wake before request");
        kani::cover!(midi.session() == Some(u32::MAX));
    }
    (board, midi)
}

fn replace(board: &Board, mut a: MidiDevice) -> MidiDevice {
    let old = a.session().expect("active");
    let path = kani::any::<u8>() & 3;
    let b = match path {
        0 => {
            // SAFETY: Single CPU, no USB interrupts, DMA, or outstanding I/O.
            let host = unsafe { a.into_port().into_storage_host() };
            assert!(board.take_usb().is_none());
            configure(device(host.into_port()))
        }
        1 => {
            drop(a);
            configure(device(board.take_usb().expect("released")))
        }
        2 => {
            a.suspend(true).expect("suspend");
            assert_eq!(a.session(), None);
            a.suspend(false).expect("resume");
            a
        }
        _ => {
            a.bus_reset();
            assert_eq!(a.session(), None);
            configure(a)
        }
    };
    let new = b.session().expect("next session");
    assert_ne!(new, old);
    kani::cover!(path == 0 && new == 0);
    kani::cover!(path == 1 && new < old);
    b
}

// Board startup shifts 16 panel bits. The short MIDI frames are smaller.
#[kani::proof]
#[kani::unwind(17)]
#[kani::stub(super::update::identity, identity)]
#[kani::stub(super::MidiDevice::setup_reply, setup_reply)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::usb::rd, read_sie)]
#[kani::stub(crate::usb::wr, write_sie)]
#[kani::stub(super::controller::send, send)]
fn update_session_isolation() {
    let (board, mut a) = first();
    let mut update = FirmwareUpdate::new();
    assert!(update.service(&mut a, &START));
    let mut b = replace(&board, a);

    // Installation must also reject the stale START *before* the first
    // service call on B. The host implementation returns -15 only after
    // passing the session check, so a fresh request is a positive control.
    let mut flash = board.take_storage().expect("exclusive flash");
    let mut attempt = |update: &mut FirmwareUpdate, usb: &mut MidiDevice| {
        // SAFETY: This host-only model has one authorized caller and no
        // second core, interrupt or DMA. No flash, SRAM or loader is touched.
        unsafe { update.install(usb, &mut flash, || {}) }
    };
    if kani::any() {
        assert!(matches!(attempt(&mut update, &mut b), Err(-16)));
    }
    assert!(!update.service(&mut b, &[]));
    assert!(update.service(&mut b, &START));
    assert!(matches!(attempt(&mut update, &mut b), Err(-15)));
    assert!(matches!(attempt(&mut update, &mut b), Err(-16)));
}

#[kani::proof]
#[kani::unwind(17)]
#[kani::stub(super::update::identity, identity)]
#[kani::stub(super::MidiDevice::setup_reply, setup_reply)]
#[kani::stub(crate::registers::read, read)]
#[kani::stub(crate::registers::write, write)]
#[kani::stub(crate::usb::rd, read_sie)]
#[kani::stub(crate::usb::wr, write_sie)]
#[kani::stub(super::controller::send, send)]
#[kani::stub(super::log::UsbLog::snapshot, snapshot)]
fn midi_session_isolation() {
    let (board, mut a) = first();
    let mut update = FirmwareUpdate::new();
    let mut log = UsbLog::new();

    // A leaves both replies blocked on EP1 and half of a START in the
    // parser. The services never observe a disconnected device.
    log.service(&mut a, &LOG);
    assert!(OFFERED.swap(false, Relaxed));
    assert!(!update.service(&mut a, &QUERY));
    assert!(OFFERED.swap(false, Relaxed));
    assert!(!update.service(&mut a, &START[..1]));
    assert!(OFFERED.swap(false, Relaxed));

    let mut b = replace(&board, a);
    BUSY.store(false, Relaxed);
    log.service(&mut b, &[]);
    assert!(!update.service(&mut b, &START[1..]));
    assert!(!OFFERED.load(Relaxed));

    // B must still be able to request both replies independently.
    log.service(&mut b, &LOG);
    assert!(OFFERED.swap(false, Relaxed));
    assert!(!update.service(&mut b, &QUERY));
    assert!(OFFERED.load(Relaxed));
}
