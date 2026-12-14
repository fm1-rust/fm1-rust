//! Replay the subscription response and first note from `fm1-base`'s
//! `test_master_and_gatt` on an already connected BLE-MIDI central.
//! <https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_central_test.c#L732-L745>

extern crate alloc;
extern crate std;

use super::{G_CCCD, LL_CONN, bgc, ble_att_reset, ble_gattc_reset, ble_ll_hw_rx, bll};
use alloc::vec::Vec;
use core::cell::RefCell;

#[derive(Debug, PartialEq)]
enum Event {
    Link(u32, u32, u32),
    Midi([u8; 4], u16, u16),
    RadioSync,
}

std::thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

// SAFETY: The test binary supplies the sole definition of each BSP hook
// with the stack's declared ABI. Record callbacks and assert after return.
#[unsafe(no_mangle)]
extern "C" fn fm1_ble_link(connected: u32, subscribed: u32, initiating: u32) {
    EVENTS.with_borrow_mut(|events| events.push(Event::Link(connected, subscribed, initiating)));
}

#[unsafe(no_mangle)]
extern "C" fn fm1_ble_rx(packet: u32, time_ms: u16, last_ms: u16) {
    EVENTS
        .with_borrow_mut(|events| events.push(Event::Midi(packet.to_le_bytes(), time_ms, last_ms)));
}

#[unsafe(no_mangle)]
extern "C" fn fm1_ble_pairing_allowed() -> core::ffi::c_int {
    0
}

#[unsafe(no_mangle)]
extern "C" fn fm1_csync() {
    // The driver needs this symbol at link time. Any call fails the trace.
    EVENTS.with_borrow_mut(|events| events.push(Event::RadioSync));
}

#[test]
fn central_receives_note_after_subscription() -> Result<(), core::num::TryFromIntError> {
    // The peer acknowledges our descriptor write, then sends a notification
    // on handle 9. Each packet includes the link layer and L2CAP headers.
    let write_response = [2, 5, 1, 0, 4, 0, 0x13];
    let note = [2, 12, 8, 0, 4, 0, 0x1b, 9, 0, 0x80, 0x80, 0x90, 60, 100];

    // SAFETY: This is the sole test using the stack globals. Start on an
    // established central link with discovery complete to bypass radio I/O.
    // Both packets are complete and live through their synchronous calls.
    unsafe {
        ble_att_reset();
        ble_gattc_reset();
        bll.state = u8::try_from(LL_CONN)?;
        bll.central = 1;
        bgc.st = u8::try_from(G_CCCD)?;
        bgc.val = 9;
        bgc.req[0] = 0x12; // ATT Write Request to enable notifications.
        ble_ll_hw_rx(
            write_response.as_ptr(),
            u16::try_from(write_response.len())?,
        );
    }
    assert_eq!(EVENTS.take(), [Event::Link(1, 1, 0)]);

    // SAFETY: The same single-threaded link now has a complete notification.
    unsafe { ble_ll_hw_rx(note.as_ptr(), u16::try_from(note.len())?) };
    assert_eq!(EVENTS.take(), [Event::Midi([0x09, 0x90, 60, 100], 0, 0)]);
    Ok(())
}
