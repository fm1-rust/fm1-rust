// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! GATT client for discovering the remote MIDI characteristic and subscribing.

use super::att::{ble_att_midi_packet, ble_att_set_mtu};
use super::central::{
    BLE_CF_AUTH, BLE_CF_GATT, BLE_CF_NO_MIDI, ble_central_gattc_auth, ble_central_gattc_fail,
    ble_central_gattc_ready,
};
use super::host::L2CAP_CID_ATT;
use super::link::{ble_ll_encrypted, ble_ll_send};
use super::midi::{MIDI_IO, MIDI_SERVICE};
use super::prim::{ble_copy, ble_eq, ble_rd16, ble_wr16, ble_zero};
use super::radio::ble_hw_time_us;

#[derive(Copy, Clone)]
#[repr(C)]
struct GattClient {
    st: u8,
    wait_sec: u8,
    due: u8,
    late_n: u8,
    late_at: u32,
    req: [u8; 23],
    req_n: u8,
    t_req: u32,
    svc_s: u16,
    svc_e: u16,
    val: u16,
    end: u16,
    cccd: u16,
    next: u16,
}
const G_READY: u32 = 7;
const G_MTU: u32 = 1;
const G_CCCD: u32 = 6;
const G_DSC: u32 = 5;
const G_FAIL: u32 = 8;
const G_CHR: u32 = 4;
const G_SVC_GRP: u32 = 3;
const G_SVC: u32 = 2;
const GE_NOT_FOUND: u32 = 10;
const GE_NOT_SUPP: u32 = 6;
const GE_ENC: u32 = 15;
const GE_KEY_SIZE: u32 = 12;
const GE_AUTHEN: u32 = 5;
const G_IDLE: u32 = 0;

static mut bgc: GattClient = GattClient {
    st: 0,
    wait_sec: 0,
    due: 0,
    late_n: 0,
    late_at: 0,
    req: [0; 23],
    req_n: 0,
    t_req: 0,
    svc_s: 0,
    svc_e: 0,
    val: 0,
    end: 0,
    cccd: 0,
    next: 0,
};

unsafe fn gc_send() {
    if ble_ll_send(
        L2CAP_CID_ATT as u16,
        &raw mut bgc.req as *mut u8,
        bgc.req_n as u16,
    ) == 0
    {
        bgc.due = 1;
        return;
    }
    bgc.due = 0;
    bgc.t_req = ble_hw_time_us();
}

unsafe fn gc_req_range(op: u8, s: u16, e: u16, type_0: u16) {
    bgc.req[0] = op;
    ble_wr16((&raw mut bgc.req as *mut u8).offset(1), s as u32);
    ble_wr16((&raw mut bgc.req as *mut u8).offset(3), e as u32);
    bgc.req_n = 5;
    if type_0 != 0 {
        ble_wr16((&raw mut bgc.req as *mut u8).offset(5), type_0 as u32);
        bgc.req_n = 7;
    }
    gc_send();
}

unsafe fn gc_fail(why: u8, code: u8) {
    bgc.st = G_FAIL as u8;
    ble_central_gattc_fail(why, code);
}

unsafe fn gc_step(st: u8) {
    bgc.st = st;
}

unsafe fn gc_find_service() {
    gc_step(G_SVC as u8);
    bgc.req[0] = 0x6;
    ble_wr16((&raw mut bgc.req as *mut u8).offset(1), 1);
    ble_wr16((&raw mut bgc.req as *mut u8).offset(3), 0xffff);
    ble_wr16((&raw mut bgc.req as *mut u8).offset(5), 0x2800);
    ble_copy(
        (&raw mut bgc.req as *mut u8).offset(7),
        MIDI_SERVICE.as_ptr(),
        16,
    );
    bgc.req_n = 23;
    gc_send();
}

unsafe fn gc_chars(from: u16) {
    gc_step(G_CHR as u8);
    gc_req_range(0x8, from, bgc.svc_e, 0x2803);
}

unsafe fn gc_descs(from: u16) {
    if from as i32 > bgc.end as i32 {
        gc_fail(BLE_CF_NO_MIDI as u8, 0);
        return;
    }
    gc_step(G_DSC as u8);
    gc_req_range(0x4, from, bgc.end, 0);
}

unsafe fn gc_subscribe() {
    gc_step(G_CCCD as u8);
    bgc.req[0] = 0x12;
    ble_wr16((&raw mut bgc.req as *mut u8).offset(1), bgc.cccd as u32);
    bgc.req[3] = 0x1;
    bgc.req[4] = 0;
    bgc.req_n = 5;
    gc_send();
}

unsafe fn gc_service(s: u16, e: u16) {
    bgc.svc_s = s;
    bgc.svc_e = e;
    bgc.val = 0;
    gc_chars(s);
}

unsafe fn gc_chars_rsp(p: *const u8, n: u16) {
    let mut i: u16 = 0;
    let el: u16 = *p.offset(1) as u16;
    let mut last: u16 = 0;
    if (el as u32) < 7 {
        return;
    }
    i = 2;
    while i as i32 + el as i32 <= n as i32 {
        let decl: u16 = ble_rd16(p.offset(i as isize));
        let v: u16 = ble_rd16(p.offset(i as isize).offset(3));
        last = decl;
        if bgc.val != 0 && decl as i32 > bgc.val as i32 {
            bgc.end = (decl as u32).wrapping_sub(1) as u16;
            gc_descs((bgc.val as u32).wrapping_add(1) as u16);
            return;
        }
        if bgc.val == 0
            && el as u32 == 21
            && ble_eq(p.offset(i as isize).offset(5), MIDI_IO.as_ptr(), 16) != 0
            && *p.offset((i as i32 + 2i32) as isize) as u32 & 0x10u32 != 0
        {
            bgc.val = v;
        }
        i = (i as i32 + el as i32) as u16;
    }
    if last as i32 >= bgc.svc_e as i32 || last == 0 {
        if bgc.val == 0 {
            gc_fail(BLE_CF_NO_MIDI as u8, 0);
            return;
        }
        bgc.end = bgc.svc_e;
        gc_descs((bgc.val as u32).wrapping_add(1) as u16);
        return;
    }
    gc_chars((last as u32).wrapping_add(1) as u16);
}

unsafe fn gc_descs_rsp(p: *const u8, n: u16) {
    let mut i: u16 = 0;
    let el: u16 = (if *p.offset(1) as u32 == 1 {
        4u32
    } else {
        18u32
    }) as u16;
    let mut last: u16 = 0;
    i = 2;
    while i as i32 + el as i32 <= n as i32 {
        last = ble_rd16(p.offset(i as isize));
        if el as u32 == 4 && ble_rd16(p.offset(i as isize).offset(2)) as u32 == 0x2902 {
            bgc.cccd = last;
            gc_subscribe();
            return;
        }
        i = (i as i32 + el as i32) as u16;
    }
    gc_descs((last as u32).wrapping_add(1) as u16);
}

unsafe fn gc_groups_rsp(p: *const u8, n: u16) {
    let mut i: u16 = 0;
    let el: u16 = *p.offset(1) as u16;
    let mut last: u16 = 0;
    if (el as u32) < 6 {
        gc_fail(BLE_CF_GATT as u8, 0);
        return;
    }
    i = 2;
    while i as i32 + el as i32 <= n as i32 {
        last = ble_rd16(p.offset(i as isize).offset(2));
        if el as u32 == 20 && ble_eq(p.offset(i as isize).offset(4), MIDI_SERVICE.as_ptr(), 16) != 0
        {
            gc_service(ble_rd16(p.offset(i as isize)), last);
            return;
        }
        i = (i as i32 + el as i32) as u16;
    }
    if last == 0 || last as u32 == 0xffff {
        gc_fail(BLE_CF_NO_MIDI as u8, 0);
        return;
    }
    gc_req_range(0x10, (last as u32).wrapping_add(1) as u16, 0xffff, 0x2800);
}

unsafe fn gc_error(p: *const u8) {
    let code: u8 = *p.offset(4);
    if code as i32 == GE_AUTHEN as i32
        || code as i32 == GE_ENC as i32
        || code as i32 == GE_KEY_SIZE as i32
    {
        if ble_central_gattc_auth(code) != 0 {
            bgc.wait_sec = 1;
        } else if code as i32 == GE_ENC as i32 && ble_ll_encrypted() != 0 && (bgc.late_n as u32) < 5
        {
            bgc.late_n = bgc.late_n.wrapping_add(1);
            bgc.late_at = ble_hw_time_us().wrapping_add(700000);
            if bgc.late_at == 0 {
                bgc.late_at = 1;
            }
        } else {
            gc_fail(BLE_CF_AUTH as u8, code);
        }
        return;
    }
    match bgc.st as i32 {
        2 => {
            if code as i32 == GE_NOT_SUPP as i32 {
                gc_step(G_SVC_GRP as u8);
                gc_req_range(0x10, 1, 0xffff, 0x2800);
            } else {
                gc_fail(
                    (if code as i32 == GE_NOT_FOUND as i32 {
                        BLE_CF_NO_MIDI as i32
                    } else {
                        BLE_CF_GATT as i32
                    }) as u8,
                    code,
                );
            }
            return;
        }
        3 => {
            gc_fail(
                (if code as i32 == GE_NOT_FOUND as i32 {
                    BLE_CF_NO_MIDI as i32
                } else {
                    BLE_CF_GATT as i32
                }) as u8,
                code,
            );
            return;
        }
        4 => {
            if code as i32 == GE_NOT_FOUND as i32 && bgc.val != 0 {
                bgc.end = bgc.svc_e;
                gc_descs((bgc.val as u32).wrapping_add(1) as u16);
            } else {
                gc_fail(
                    (if code as i32 == GE_NOT_FOUND as i32 {
                        BLE_CF_NO_MIDI as i32
                    } else {
                        BLE_CF_GATT as i32
                    }) as u8,
                    code,
                );
            }
            return;
        }
        5 => {
            gc_fail(
                (if code as i32 == GE_NOT_FOUND as i32 {
                    BLE_CF_NO_MIDI as i32
                } else {
                    BLE_CF_GATT as i32
                }) as u8,
                code,
            );
            return;
        }
        _ => {
            gc_fail(BLE_CF_GATT as u8, code);
            return;
        }
    };
}

pub(super) unsafe fn ble_gattc_reset() {
    ble_zero(&raw mut bgc as *mut u8, size_of::<GattClient>() as u32);
}

pub(super) unsafe fn ble_gattc_start() {
    ble_gattc_reset();
    gc_step(G_MTU as u8);
    bgc.req[0] = 0x2;
    ble_wr16((&raw mut bgc.req as *mut u8).offset(1), 247);
    bgc.req_n = 3;
    gc_send();
}

pub(super) unsafe fn ble_gattc_retry() {
    if bgc.wait_sec == 0 {
        return;
    }
    bgc.wait_sec = 0;
    gc_send();
}

pub(super) unsafe fn ble_gattc_midi() -> u16 {
    return (if bgc.st as i32 == G_READY as i32 {
        bgc.val as u32
    } else {
        0u32
    }) as u16;
}

pub(super) unsafe fn ble_gattc_rx(p: *const u8, n: u16) -> i32 {
    let op: u8 = *p;
    if op as u32 == 0x1b || op as u32 == 0x1d {
        if op as u32 == 0x1d {
            static mut conf: u8 = 0x1eu8;
            ble_ll_send(L2CAP_CID_ATT as u16, &raw const conf, 1);
        }
        if n as u32 >= 3
            && bgc.st as i32 == G_READY as i32
            && ble_rd16(p.offset(1)) as i32 == bgc.val as i32
        {
            ble_att_midi_packet(p.offset(3), (n as u32).wrapping_sub(3) as u16);
        }
        return 1;
    }
    if op as u32 != 0x1 && (op as u32 & 1u32 == 0 || op as u32 > 0x19) {
        return 0;
    }
    if bgc.st as i32 == G_IDLE as i32
        || bgc.st as i32 == G_READY as i32
        || bgc.st as i32 == G_FAIL as i32
        || bgc.wait_sec != 0
        || bgc.late_at != 0
    {
        return 1;
    }
    if op as u32 == 0x1 {
        if n as u32 == 5 && *p.offset(1) as i32 == bgc.req[0] as i32 {
            bgc.t_req = 0;
            gc_error(p);
        }
        return 1;
    }
    if op as i32 != (bgc.req[0] as u32).wrapping_add(1) as u8 as i32 {
        return 1;
    }
    bgc.t_req = 0;
    match bgc.st as i32 {
        1 => {
            if n as u32 == 3 {
                let m: u16 = ble_rd16(p.offset(1));
                ble_att_set_mtu((if (m as u32) < 23 { 23u32 } else { m as u32 }) as u16);
            }
            gc_find_service();
            return 1;
        }
        2 => {
            if n as u32 >= 5 {
                gc_service(ble_rd16(p.offset(1)), ble_rd16(p.offset(3)));
            } else {
                gc_fail(BLE_CF_GATT as u8, 0);
            }
            return 1;
        }
        3 => {
            if n as u32 >= 2 {
                gc_groups_rsp(p, n);
            }
            return 1;
        }
        4 => {
            if n as u32 >= 2 {
                gc_chars_rsp(p, n);
            }
            return 1;
        }
        5 => {
            if n as u32 >= 2 {
                gc_descs_rsp(p, n);
            }
            return 1;
        }
        6 => {
            gc_step(G_READY as u8);
            ble_central_gattc_ready();
            return 1;
        }
        _ => return 1,
    };
}

pub(super) unsafe fn ble_gattc_event(now: u32) {
    if bgc.st as i32 == G_IDLE as i32
        || bgc.st as i32 == G_READY as i32
        || bgc.st as i32 == G_FAIL as i32
        || bgc.wait_sec != 0
    {
        return;
    }
    if bgc.late_at != 0 {
        if now.wrapping_sub(bgc.late_at) as i32 >= 0 {
            bgc.late_at = 0;
            gc_send();
        }
        return;
    }
    if bgc.due != 0 {
        gc_send();
        return;
    }
    if bgc.t_req != 0 && now.wrapping_sub(bgc.t_req) > 30000000 {
        gc_fail(BLE_CF_GATT as u8, 0xff);
    }
}

#[cfg(test)]
mod tests {
    //! Adapted from the central and malformed response cases in [fm1-base].
    //!
    //! [fm1-base]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_central_test.c

    use super::{ble_gattc_event, ble_hw_time_us};
    use crate::stack::att::ble_att_event;
    use crate::stack::central::{
        BLE_CF_GATT, BLE_CF_NO_MIDI, ble_central_code, ble_central_connect, ble_central_fail,
        ble_peer,
    };
    use crate::stack::host::ble_enable;
    use crate::stack::initiator::ble_ll_hw_master_start;
    use crate::stack::radio::{Event, Peer};
    use crate::stack::scan::ble_ll_scan;

    fn connect() -> Peer {
        let mut peer = Peer::new();
        let remote = ble_peer {
            addr: [0x37, 0x37, 0x4b, 0x65, 0x79, 0xc4],
            addr_rand: 1,
            bonded: 0,
            sec: 0,
            ltk: [0; 16],
            rand: [0; 8],
            ediv: 0,
        };

        // SAFETY: The peer holds the stack lock. Connection setup copies
        // the address and keys before the simulated radio starts the link.
        unsafe {
            ble_ll_scan(1);
            ble_enable(1);
            assert_eq!(ble_central_connect(&remote), 1);
            ble_ll_hw_master_start();
        }
        assert_eq!(peer.events(), [Event::Link(1, 0, 0)]);
        assert_eq!(peer.tx(), [2, 7, 3, 0, 4, 0, 0x02, 247, 0]);
        peer
    }

    fn exchange_mtu(peer: &mut Peer) {
        // Negotiate an MTU of 185. The central must search the full handle
        // range for the primary service with the BLE-MIDI UUID.
        peer.rx(&[2, 7, 3, 0, 4, 0, 0x03, 185, 0]);
        assert_eq!(
            peer.tx(),
            [
                2, 27, 23, 0, 4, 0, 6, 1, 0, 0xff, 0xff, 0, 0x28, 0, 0xc7, 0xc4, 0x4e, 0xe3, 0x6c,
                0x51, 0xa7, 0x33, 0x4b, 0xe8, 0xed, 0x5a, 0x0e, 0xb8, 3,
            ]
        );
    }

    #[test]
    fn central_receives_note_after_subscription() {
        let mut peer = connect();
        exchange_mtu(&mut peer);

        // The peer's service spans handles 7 through 11. Its characteristic
        // declaration at 8 names value handle 9, distinct from our server's 14.
        peer.rx(&[2, 9, 5, 0, 4, 0, 7, 7, 0, 11, 0]);
        assert_eq!(peer.tx(), [2, 11, 7, 0, 4, 0, 8, 7, 0, 11, 0, 3, 0x28]);
        peer.rx(&[
            2, 27, 23, 0, 4, 0, 9, 21, 8, 0, 0x14, 9, 0, 0xf3, 0x6b, 0x10, 0x9d, 0x66, 0xf2, 0xa9,
            0xa1, 0x12, 0x41, 0x68, 0x38, 0xdb, 0xe5, 0x72, 0x77,
        ]);
        assert_eq!(peer.tx(), [2, 11, 7, 0, 4, 0, 8, 9, 0, 11, 0, 3, 0x28]);

        // No more characteristics. Find the descriptor at 10 and check the
        // write that enables notifications. Only its response makes us ready.
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 8, 9, 0, 0x0a]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 4, 10, 0, 11, 0]);
        peer.rx(&[2, 10, 6, 0, 4, 0, 5, 1, 10, 0, 2, 0x29]);
        assert_eq!(peer.tx(), [2, 9, 5, 0, 4, 0, 0x12, 10, 0, 1, 0]);
        assert!(peer.events().is_empty());
        peer.rx(&[2, 5, 1, 0, 4, 0, 0x13]);
        assert_eq!(peer.events(), [Event::Link(1, 1, 0)]);

        // Ignore a notification from another characteristic. Deliver the
        // original smoke test's Note On exactly once from the discovered one.
        let mut note = [2, 12, 8, 0, 4, 0, 0x1b, 6, 0, 0x80, 0x80, 0x90, 60, 100];
        peer.rx(&note);
        assert!(peer.events().is_empty());
        note[7] = 9;
        peer.rx(&note);
        assert_eq!(peer.events(), [Event::Midi([0x09, 0x90, 60, 100], 0, 0)]);

        // In the other direction a central writes without response.
        peer.send([0x09, 0x90, 64, 80], 0);
        // SAFETY: The peer owns the connection and queued message.
        unsafe { ble_att_event() };
        assert_eq!(
            peer.tx(),
            [2, 12, 8, 0, 4, 0, 0x52, 9, 0, 0x80, 0x80, 0x90, 64, 80]
        );
    }

    #[test]
    fn disconnect_returns_the_central_to_scanning() {
        use crate::stack::link::ble_ll_hw_event_end;
        use crate::stack::scan::ble_ll_scanning;

        let mut peer = connect();
        // A remote termination during discovery must also discard the
        // outstanding MTU request. Late replies cannot make the link ready.
        peer.rx(&[3, 2, 2, 0x13]);
        // SAFETY: The peer owns the radio through the end of this event.
        unsafe {
            ble_ll_hw_event_end(0, 1);
            assert_eq!(ble_ll_scanning(), 1);
            assert_eq!(ble_central_code(), 0x13);
        }
        assert_eq!(peer.events(), [Event::Link(0, 0, 0)]);
        peer.rx(&[2, 7, 3, 0, 4, 0, 0x03, 185, 0]);
        assert!(peer.tx().is_empty());
        assert!(peer.events().is_empty());
    }

    #[test]
    fn missing_midi_service_is_reported() {
        let mut peer = connect();
        exchange_mtu(&mut peer);
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 6, 1, 0, 0x0a]);
        // SAFETY: The peer owns the central state.
        assert_eq!(unsafe { u32::from(ble_central_fail()) }, BLE_CF_NO_MIDI);
    }

    #[test]
    fn zero_length_service_records_end_discovery() {
        let mut peer = connect();
        exchange_mtu(&mut peer);
        // Request Not Supported forces Read By Group Type. A zero record
        // size would leave the parser at the same offset indefinitely.
        peer.rx(&[2, 9, 5, 0, 4, 0, 1, 6, 1, 0, 6]);
        assert_eq!(
            peer.tx(),
            [2, 11, 7, 0, 4, 0, 0x10, 1, 0, 0xff, 0xff, 0, 0x28]
        );
        peer.rx(&[2, 6, 2, 0, 4, 0, 0x11, 0]);
        // SAFETY: The peer owns the central state.
        assert_eq!(unsafe { u32::from(ble_central_fail()) }, BLE_CF_GATT);
    }

    #[test]
    fn unrelated_response_does_not_cancel_the_mtu_timeout() {
        let mut peer = connect();
        peer.rx(&[2, 6, 2, 0, 4, 0, 0x0b, 0]);
        // SAFETY: The peer owns the pending request. Advance the GATT clock
        // to the 30-second deadline and one microsecond beyond it.
        unsafe {
            ble_gattc_event(ble_hw_time_us() + 30_000_000);
            assert_eq!(ble_central_fail(), 0);
            ble_gattc_event(ble_hw_time_us() + 30_000_001);
            assert_eq!(u32::from(ble_central_fail()), BLE_CF_GATT);
            assert_eq!(ble_central_code(), 0xff);
        }
    }
}
