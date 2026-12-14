// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! BLE-MIDI packet framing, running status, timestamps, and SysEx.

// Both roles expose the same BLE-MIDI service and characteristic.
// The UUID octets appear least significant first on the wire.
pub(super) static MIDI_SERVICE: [u8; 16] = [
    0x00, 0xc7, 0xc4, 0x4e, 0xe3, 0x6c, 0x51, 0xa7, 0x33, 0x4b, 0xe8, 0xed, 0x5a, 0x0e, 0xb8, 0x03,
];
pub(super) static MIDI_IO: [u8; 16] = [
    0xf3, 0x6b, 0x10, 0x9d, 0x66, 0xf2, 0xa9, 0xa1, 0x12, 0x41, 0x68, 0x38, 0xdb, 0xe5, 0x72, 0x77,
];

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_midi_enc {
    pub(super) buf: *mut u8,
    pub(super) cap: u16,
    pub(super) len: u16,
    pub(super) hi: u8,
    pub(super) lo: u8,
    pub(super) rs: u8,
    pub(super) sysex: u8,
}

type ble_midi_sink = Option<unsafe fn(*mut core::ffi::c_void, u32, u16)>;

#[derive(Copy, Clone)]
#[repr(C)]
pub(super) struct ble_midi_dec {
    pub(super) rs: u8,
    pub(super) need: u8,
    pub(super) got: u8,
    pub(super) d: [u8; 2],
    pub(super) cur: u8,
    pub(super) sysex: u8,
    pub(super) sx_n: u8,
    pub(super) sx: [u8; 3],
}

static BM_CIN_LEN: [u8; 16] = [0, 0, 2, 3, 3, 1, 2, 3, 3, 3, 3, 3, 2, 2, 3, 1];

unsafe fn bm_data_len(st: u8) -> u8 {
    if (st as u32) < 0xf0 {
        return (if st as u32 & 0xe0u32 == 0xc0 {
            1u32
        } else {
            2u32
        }) as u8;
    }
    return (if st as u32 == 0xf2 {
        2u32
    } else if st as u32 == 0xf1 || st as u32 == 0xf3 {
        1u32
    } else {
        0u32
    }) as u8;
}

pub(super) unsafe fn ble_midi_enc_reset(e: *mut ble_midi_enc) {
    (*e).sysex = 0;
}

pub(super) unsafe fn ble_midi_enc_begin(e: *mut ble_midi_enc, buf: *mut u8, cap: u16) {
    (*e).buf = buf;
    (*e).cap = cap;
    (*e).len = 0;
    (*e).lo = 0xff;
    (*e).rs = 0;
}

pub(super) unsafe fn ble_midi_enc_len(e: *const ble_midi_enc) -> u16 {
    return (if (*e).len as u32 > 1 {
        (*e).len as i32
    } else {
        0i32
    }) as u16;
}

unsafe fn bm_kind(cin: u32, b: *const u8, n: u32, open: u8) -> core::ffi::c_char {
    let mut i: u32 = 0;
    let last: u32 = n.wrapping_sub(1);
    if cin >= 8 {
        return (if cin == 0xf {
            if *b as u32 >= 0xf8 {
                'r' as i32
            } else if *b as u32 == 0xf6 {
                's' as i32
            } else {
                0i32
            }
        } else if (*b as i32 >> 4) as u32 == cin
            && (*b.offset(1) as u32 | (if n > 2 { *b.offset(2) as u32 } else { 0u32 })) & 0x80u32
                == 0
        {
            'c' as i32
        } else {
            0i32
        }) as core::ffi::c_char;
    }
    if cin == 2 || cin == 3 || cin == 5 && *b as u32 != 0xf7 {
        return (if (bm_data_len(*b) as u32).wrapping_add(1) == n
            && *b as u32 >= 0xf1
            && *b as u32 <= 0xf6
            && *b as u32 != 0xf4
            && *b as u32 != 0xf5
            && !(n > 1 && *b.offset(1) as u32 & 0x80u32 != 0)
            && !(n > 2 && *b.offset(2) as u32 & 0x80u32 != 0)
        {
            's' as i32
        } else {
            0i32
        }) as core::ffi::c_char;
    }
    i = 0;
    while i < n {
        if if *b.offset(i as isize) as u32 == 0xf0 {
            (i != 0) as i32
        } else if *b.offset(i as isize) as u32 == 0xf7 {
            (cin == 4 || i != last) as i32
        } else {
            (*b.offset(i as isize) as u32 & 0x80u32 != 0) as i32
        } != 0
        {
            return 0;
        }
        i = i.wrapping_add(1);
    }
    return (if *b as u32 == 0xf0 || open != 0 {
        'x' as i32
    } else {
        0i32
    }) as core::ffi::c_char;
}

pub(super) unsafe fn ble_midi_enc_add(e: *mut ble_midi_enc, pkt: u32, t_ms: u32) -> i32 {
    let mut b: [u8; 3] = [0; 3];
    let mut o: [u8; 8] = [0; 8];
    let hi: u8 = (t_ms >> 7 & 0x3fu32) as u8;
    let lo: u8 = (t_ms & 0x7fu32) as u8;
    let cin: u32 = pkt & 15u32;
    let n: u32 = BM_CIN_LEN[cin as usize] as u32;
    let mut i: u32 = 0;
    let mut k: u32 = 0;
    let mut ts: u32 = 0;
    let fresh: u32 = ((*e).len == 0) as u32;
    let mut kind: core::ffi::c_char = 0;
    b[0] = (pkt >> 8) as u8;
    b[1] = (pkt >> 16) as u8;
    b[2] = (pkt >> 24) as u8;
    if n == 0 || {
        kind = bm_kind(cin, &raw mut b as *mut u8, n, (*e).sysex);
        kind == 0
    } {
        return -1i32;
    }
    if kind as i32 == 'c' as i32 && 1i32 != 0 && (*e).rs as i32 == b[0] as i32 && fresh == 0 {
        let fresh10 = k;
        k = k.wrapping_add(1);
        o[fresh10 as usize] = (0x80u32 | lo as u32) as u8;
        ts = 1;
        i = 1;
        while i < n {
            let fresh11 = k;
            k = k.wrapping_add(1);
            o[fresh11 as usize] = b[i as usize];
            i = i.wrapping_add(1);
        }
    } else {
        i = 0;
        while i < n {
            if b[i as usize] as u32 & 0x80u32 != 0 {
                let fresh12 = k;
                k = k.wrapping_add(1);
                o[fresh12 as usize] = (0x80u32 | lo as u32) as u8;
                ts = 1;
            }
            let fresh13 = k;
            k = k.wrapping_add(1);
            o[fresh13 as usize] = b[i as usize];
            i = i.wrapping_add(1);
        }
    }
    if ts != 0 && fresh == 0 {
        let up: u8 = (((*e).hi as u32).wrapping_add(1) & 0x3fu32) as u8;
        if if (*e).lo as u32 == 0xff {
            (hi as i32 != (*e).hi as i32) as i32
        } else {
            !(hi as i32 == (*e).hi as i32 && lo as i32 >= (*e).lo as i32
                || hi as i32 == up as i32 && (lo as i32) < (*e).lo as i32) as i32
        } != 0
        {
            return 0;
        }
    }
    if ((*e).len as u32).wrapping_add(fresh).wrapping_add(k) > (*e).cap as u32 {
        return 0;
    }
    if fresh != 0 {
        let fresh14 = (*e).len;
        (*e).len = (*e).len.wrapping_add(1);
        *(*e).buf.offset(fresh14 as isize) = (0x80u32 | hi as u32) as u8;
        (*e).hi = hi;
    }
    i = 0;
    while i < k {
        let fresh15 = (*e).len;
        (*e).len = (*e).len.wrapping_add(1);
        *(*e).buf.offset(fresh15 as isize) = o[i as usize];
        i = i.wrapping_add(1);
    }
    if ts != 0 {
        (*e).hi = hi;
        (*e).lo = lo;
    }
    if kind as i32 == 'x' as i32 {
        (*e).sysex = (b[n.wrapping_sub(1) as usize] as u32 != 0xf7) as u8;
        (*e).rs = 0;
    } else if kind as i32 != 'r' as i32 {
        (*e).sysex = 0;
        (*e).rs = (if kind as i32 == 'c' as i32 {
            b[0] as u32
        } else {
            0u32
        }) as u8;
    }
    return 1;
}

pub(super) unsafe fn ble_midi_dec_reset(d: *mut ble_midi_dec) {
    (*d).sx_n = 0;
    (*d).sysex = (*d).sx_n;
    (*d).cur = (*d).sysex;
    (*d).got = (*d).cur;
    (*d).need = (*d).got;
    (*d).rs = (*d).need;
}

unsafe fn bm_sx_put(
    d: *mut ble_midi_dec,
    b: u8,
    ts: u16,
    sink: ble_midi_sink,
    ctx: *mut core::ffi::c_void,
) {
    let fresh16 = (*d).sx_n;
    (*d).sx_n = (*d).sx_n.wrapping_add(1);
    (*d).sx[fresh16 as usize] = b;
    if b as u32 == 0xf7 {
        let mut pkt: u32 = 4u32.wrapping_add((*d).sx_n as u32);
        let mut i: u32 = 0;
        i = 0;
        while i < (*d).sx_n as u32 {
            pkt |= ((*d).sx[i as usize] as u32) << 8u32.wrapping_add(8u32.wrapping_mul(i));
            i = i.wrapping_add(1);
        }
        sink.expect("non-null function pointer")(ctx, pkt, ts);
        (*d).sx_n = 0;
        (*d).sysex = 0;
    } else if (*d).sx_n as u32 == 3 {
        sink.expect("non-null function pointer")(
            ctx,
            4u32 | ((*d).sx[0] as u32) << 8 | ((*d).sx[1] as u32) << 16 | ((*d).sx[2] as u32) << 24,
            ts,
        );
        (*d).sx_n = 0;
    }
}

unsafe fn bm_emit(d: *mut ble_midi_dec, ts: u16, sink: ble_midi_sink, ctx: *mut core::ffi::c_void) {
    let st: u32 = (*d).cur as u32;
    let cin: u32 = if st < 0xf0 {
        st >> 4
    } else if (*d).need as u32 == 2 {
        3u32
    } else if (*d).need as u32 == 1 {
        2u32
    } else {
        5u32
    };
    sink.expect("non-null function pointer")(
        ctx,
        cin | st << 8 | ((*d).d[0] as u32) << 16 | ((*d).d[1] as u32) << 24,
        ts,
    );
    (*d).got = 0;
    (*d).d[1] = 0;
    (*d).d[0] = (*d).d[1];
    if st >= 0xf0 {
        (*d).cur = 0;
    }
}

unsafe fn bm_status(
    d: *mut ble_midi_dec,
    b: u8,
    ts: u16,
    sink: ble_midi_sink,
    ctx: *mut core::ffi::c_void,
) {
    if b as u32 >= 0xf8 {
        sink.expect("non-null function pointer")(ctx, 0xfu32 | (b as u32) << 8, ts);
        return;
    }
    if (*d).sysex != 0 {
        if b as u32 == 0xf7 {
            bm_sx_put(d, b, ts, sink, ctx);
            return;
        }
        (*d).sysex = 0;
        (*d).sx_n = 0;
    }
    (*d).got = 0;
    (*d).d[1] = 0;
    (*d).d[0] = (*d).d[1];
    if b as u32 == 0xf0 {
        (*d).cur = 0;
        (*d).rs = (*d).cur;
        (*d).sysex = 1;
        bm_sx_put(d, b, ts, sink, ctx);
        return;
    }
    if b as u32 == 0xf7 || b as u32 == 0xf4 || b as u32 == 0xf5 {
        (*d).cur = 0;
        (*d).rs = (*d).cur;
        return;
    }
    (*d).cur = b;
    (*d).need = bm_data_len(b);
    (*d).rs = (if (b as u32) < 0xf0 { b as u32 } else { 0u32 }) as u8;
    if (*d).need == 0 {
        bm_emit(d, ts, sink, ctx);
    }
}

unsafe fn bm_data(
    d: *mut ble_midi_dec,
    b: u8,
    ts: u16,
    sink: ble_midi_sink,
    ctx: *mut core::ffi::c_void,
) {
    if (*d).sysex != 0 {
        bm_sx_put(d, b, ts, sink, ctx);
        return;
    }
    if (*d).cur == 0 {
        if (*d).rs == 0 {
            return;
        }
        (*d).cur = (*d).rs;
        (*d).need = bm_data_len((*d).rs);
        (*d).got = 0;
    }
    let fresh17 = (*d).got;
    (*d).got = (*d).got.wrapping_add(1);
    (*d).d[fresh17 as usize] = b;
    if (*d).got as i32 == (*d).need as i32 {
        bm_emit(d, ts, sink, ctx);
    }
}

pub(super) unsafe fn ble_midi_dec(
    d: *mut ble_midi_dec,
    p: *const u8,
    n: u16,
    sink: ble_midi_sink,
    ctx: *mut core::ffi::c_void,
) -> i32 {
    let mut i: u32 = 0;
    let mut hi: u32 = 0;
    let mut lo: u32 = 0xff;
    let mut ts: u32 = 0;
    let mut after_ts: u32 = 0;
    if (n as u32) < 1 || *p as u32 & 0xc0u32 != 0x80 {
        return 0;
    }
    hi = *p as u32 & 0x3fu32;
    ts = hi << 7;
    i = 1;
    while i < n as u32 {
        let b: u8 = *p.offset(i as isize);
        if b as u32 & 0x80u32 == 0 {
            bm_data(d, b, ts as u16, sink, ctx);
            after_ts = 0;
        } else if after_ts == 0 {
            if lo != 0xff && (b as u32 & 0x7fu32) < lo {
                hi = hi.wrapping_add(1) & 0x3fu32;
            }
            lo = b as u32 & 0x7fu32;
            ts = hi << 7 | lo;
            after_ts = 1;
        } else {
            bm_status(d, b, ts as u16, sink, ctx);
            after_ts = 0;
        }
        i = i.wrapping_add(1);
    }
    if (*d).sysex == 0 {
        (*d).cur = 0;
        (*d).got = 0;
    }
    return 1;
}

pub(super) unsafe fn ble_midi_last_ts(p: *const u8, n: u16) -> u16 {
    let mut i: u32 = 0;
    let mut hi: u32 = 0;
    let mut lo: u32 = 0xff;
    let mut after_ts: u32 = 0;
    if n == 0 {
        return 0;
    }
    hi = *p as u32 & 0x3fu32;
    i = 1;
    while i < n as u32 {
        if *p.offset(i as isize) as u32 & 0x80u32 == 0 {
            after_ts = 0;
        } else if after_ts == 0 {
            if lo != 0xff && (*p.offset(i as isize) as u32 & 0x7fu32) < lo {
                hi = hi.wrapping_add(1) & 0x3fu32;
            }
            lo = *p.offset(i as isize) as u32 & 0x7fu32;
            after_ts = 1;
        } else {
            after_ts = 0;
        }
        i = i.wrapping_add(1);
    }
    return (hi << 7 | (if lo == 0xff { 0u32 } else { lo })) as u16;
}

#[cfg(test)]
mod tests {
    //! Selected BLE-MIDI vectors from [fm1-base], including packet boundaries.
    //!
    //! [fm1-base]: https://github.com/charlesvestal/fm1-base/blob/a62027dd80f663e1bec8e22662c8343872d76cb8/tests/bt/ble_midi_test.c

    use super::*;
    use core::{ffi::c_void, slice::Iter};

    // USB-MIDI carries the code index number first, then up to three MIDI
    // bytes. Each decoded event also carries a 13-bit time in milliseconds.
    type Event = ([u8; 4], u16);

    unsafe fn check_event(ctx: *mut c_void, packet: u32, time: u16) {
        // SAFETY: decode passes its exclusive iterator for this synchronous call.
        let remaining = unsafe { &mut *ctx.cast::<Iter<'_, Event>>() };
        assert_eq!(remaining.next(), Some(&(packet.to_le_bytes(), time)));
    }

    fn decode(packets: &[&[u8]], accepted: bool, expected: &[Event]) {
        // SAFETY: All decoder fields are bytes or byte arrays.
        let mut decoder: ble_midi_dec = unsafe { core::mem::zeroed() };
        let mut remaining = expected.iter();
        for packet in packets {
            let len = u16::try_from(packet.len()).expect("packet too large");
            let ctx = (&raw mut remaining).cast();
            // SAFETY: The packet, decoder, and iterator live through all callbacks.
            let result =
                unsafe { ble_midi_dec(&mut decoder, packet.as_ptr(), len, Some(check_event), ctx) };
            assert_eq!(result, i32::from(accepted), "{packet:02x?}");
        }
        assert_eq!(remaining.len(), 0);
    }

    fn encoder() -> ble_midi_enc {
        // SAFETY: The fields are integers and a nullable raw buffer pointer.
        unsafe { core::mem::zeroed() }
    }

    // A 1 consumes the event, 0 defers it, and -1 drops it.
    fn encode<const N: usize>(
        enc: &mut ble_midi_enc,
        cap: u16,
        events: [Event; N],
        results: [i32; N],
        expected: &[u8],
    ) {
        let mut bytes = [0xa5; 64];
        assert!(usize::from(cap) <= bytes.len());
        // SAFETY: Each call binds a fresh buffer large enough for cap bytes.
        // It stays exclusively available to the encoder until the last write.
        unsafe {
            ble_midi_enc_begin(enc, bytes.as_mut_ptr(), cap);
            assert_eq!(ble_midi_enc_len(enc), 0);
            for ((event, time), result) in events.into_iter().zip(results) {
                let packet = u32::from_le_bytes(event);
                assert_eq!(ble_midi_enc_add(enc, packet, time.into()), result);
            }
            assert_eq!(usize::from(ble_midi_enc_len(enc)), expected.len());
        }
        assert_eq!(&bytes[..expected.len()], expected);
        assert!(bytes[expected.len()..].iter().all(|&b| b == 0xa5));
    }

    #[test]
    fn real_time_preserves_running_status_within_a_packet() {
        let mut enc = encoder();
        let wire = [
            0x87, 0xe8, 0x90, 60, 100, 0xe9, 62, 100, 0xe9, 0xf8, 0xea, 64, 100, 0xea, 0x80, 60, 0,
        ];
        let events = [
            ([9, 0x90, 60, 100], 1000),
            ([9, 0x90, 62, 100], 1001),
            ([15, 0xf8, 0, 0], 1001),
            ([9, 0x90, 64, 100], 1002),
            ([8, 0x80, 60, 0], 1002),
        ];
        encode(&mut enc, 20, events, [1; 5], &wire);
        decode(&[&wire], true, &events);

        // A new packet needs its own status even when the channel is unchanged.
        let next = [0x87, 0xea, 0x80, 60, 0];
        encode(&mut enc, 20, [events[4]], [1], &next);
    }

    #[test]
    fn running_status_reuses_time_until_the_next_timestamp() {
        let wire = [0x81, 0x85, 0x90, 60, 100, 62, 100, 0x87, 64, 0];
        let events = [
            ([9, 0x90, 60, 100], 133),
            ([9, 0x90, 62, 100], 133),
            ([9, 0x90, 64, 0], 135),
        ];
        decode(&[&wire], true, &events);
    }

    #[test]
    fn timestamp_wrap_advances_the_high_six_bits_modulo_64() {
        let wire = [
            0x85, 0xff, 0xb0, 7, 16, 0x81, 0xb0, 7, 17, 0x83, 0xf8, 0x82, 0xfa,
        ];
        // A decrease in the low seven bits advances the high part by one.
        let events = [
            ([11, 0xb0, 7, 16], 5 << 7 | 127),
            ([11, 0xb0, 7, 17], 6 << 7 | 1),
            ([15, 0xf8, 0, 0], 6 << 7 | 3),
            ([15, 0xfa, 0, 0], 7 << 7 | 2),
        ];
        decode(&[&wire], true, &events);
        let len = u16::try_from(wire.len()).expect("packet too large");
        // SAFETY: The packet contains exactly len readable bytes.
        assert_eq!(unsafe { ble_midi_last_ts(wire.as_ptr(), len) }, 7 << 7 | 2);
        decode(
            &[&[0xbf, 0xff, 0x80, 1, 2, 0x81, 127, 0]],
            true,
            &[([8, 0x80, 1, 2], 8191), ([8, 0x80, 127, 0], 1)],
        );
    }

    #[test]
    fn encoder_defers_ambiguous_time_jumps_without_appending_bytes() {
        let events = [
            ([9, 0x90, 1, 1], 127),
            ([9, 0x90, 2, 1], 129),
            ([9, 0x90, 3, 1], 329),
            ([9, 0x90, 3, 1], 120),
        ];
        let wire = [0x80, 0xff, 0x90, 1, 1, 0x81, 2, 1];
        encode(&mut encoder(), 64, events, [1, 1, 0, 0], &wire);
    }

    #[test]
    fn sysex_retries_the_end_in_a_continuation_packet() {
        let mut enc = encoder();
        let start = [0x80, 0x8a, 0xf0, 1, 2, 3, 4, 5];
        let end = [0x80, 6, 0x8b, 0xf7];
        let events = [
            ([4, 0xf0, 1, 2], 10),
            ([4, 3, 4, 5], 10),
            ([6, 6, 0xf7, 0], 11),
        ];
        encode(&mut enc, 8, events, [1, 1, 0], &start);
        encode(&mut enc, 8, [events[2]], [1], &end);
        assert_eq!(enc.sysex, 0);
        decode(&[&start, &end], true, &events);
    }

    #[test]
    fn real_time_inside_fragmented_sysex_preserves_pending_bytes() {
        // The second packet starts with data, so its first group inherits
        // only the high timestamp bits from that packet's header.
        decode(
            &[
                &[0x80, 0x81, 0xf0, 1],
                &[0x80, 2, 3, 0x81, 0xf8, 4],
                &[0x80, 5, 0x82, 0xf7],
            ],
            true,
            &[
                ([4, 0xf0, 1, 2], 0),
                ([15, 0xf8, 0, 0], 1),
                ([4, 3, 4, 5], 0),
                ([5, 0xf7, 0, 0], 2),
            ],
        );
    }

    #[test]
    fn decoder_rejects_bad_headers_and_discards_incomplete_messages() {
        decode(&[&[], &[0x40, 0x80, 0xf8], &[0xc0, 0x80, 0xf8]], false, &[]);
        decode(
            &[
                &[0x80],
                &[0x80, 0x81, 0x90, 60],
                &[0x80, 0x81, 100],
                &[0x80, 0x81, 0xf7, 0x81, 0xf4, 5],
            ],
            true,
            &[],
        );
        let interrupted = [0x80, 0x81, 0xf0, 1, 0x82, 0x90, 60, 100];
        decode(&[&interrupted], true, &[([9, 0x90, 60, 100], 2)]);
    }

    #[test]
    fn encoder_drops_invalid_events_without_starting_a_packet() {
        let invalid = [
            [0, 0x90, 1, 1],
            [1, 0x90, 1, 1],
            [9, 0x80, 1, 1],
            [9, 0x90, 0x81, 1],
            [4, 1, 2, 3],
            [15, 0x40, 0, 0],
        ];
        encode(&mut encoder(), 64, invalid.map(|p| (p, 0)), [-1; 6], &[]);
    }
}
