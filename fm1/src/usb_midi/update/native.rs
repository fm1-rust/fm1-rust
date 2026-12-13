//! Synchronous transport hooks for Felucca's first stage. Only the CPU0 USB
//! task enters these hooks; none of the pointers cross an interrupt or a poll.
use super::{MidiDevice, OtaFrame, PacketBuffer, SysExPackets, ota_payload};
use crate::time::{Timers, cycles};
use core::ffi::c_void;

pub(super) struct Link<'a> {
    usb: &'a mut MidiDevice,
    session: Option<u32>,
    idle: &'a mut dyn FnMut(),
    frame: OtaFrame,
    batch: PacketBuffer,
    pending: core::ops::Range<usize>,
}

impl<'a> Link<'a> {
    pub(super) fn new(usb: &'a mut MidiDevice, idle: &'a mut dyn FnMut()) -> Self {
        Self {
            session: usb.session(),
            usb,
            idle,
            frame: OtaFrame::new(),
            batch: PacketBuffer::default(),
            pending: 0..0,
        }
    }

    fn poll(&mut self) {
        self.usb.poll();
        (self.idle)();
    }

    fn receive(&mut self, out: &mut [u8]) -> usize {
        if self.usb.session() != self.session {
            return 0;
        }
        if self.pending.is_empty() {
            self.pending = 0..self.usb.receive(&mut self.batch).len();
        }
        for i in self.pending.by_ref() {
            if let Some(frame) = ota_payload(&mut self.frame, self.batch[i]) {
                out[..frame.len()].copy_from_slice(frame);
                return frame.len();
            }
        }
        0
    }
}

unsafe extern "C" {
    pub(super) fn fm1_update_session(link: *mut c_void) -> i32;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fm1_update_rx(ctx: *mut Link<'_>, out: *mut u8, n: u32) -> u32 {
    // SAFETY: ota_frame_get supplies its entire 640-byte C array and the
    // synchronous Rust caller's sole live context. Neither is retained.
    let (link, out) = unsafe { (&mut *ctx, core::slice::from_raw_parts_mut(out, n as usize)) };
    u32::try_from(link.receive(out)).expect("640-byte receive buffer")
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fm1_update_tx(ctx: *mut Link<'_>, p: *const u8, n: u32) -> i32 {
    // SAFETY: ota_send_msg supplies its initialized wire prefix and the
    // synchronous Rust caller's sole live context.
    let (link, wire) = unsafe { (&mut *ctx, core::slice::from_raw_parts(p, n as usize)) };
    if wire.len() > 48 {
        return -1;
    }
    let Some(mut pending) = SysExPackets::new(wire) else {
        return -1;
    };
    let mut buf = PacketBuffer::default();
    let start = cycles();
    while pending.len() != 0 {
        link.poll();
        if link.usb.session() != link.session || cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ
        {
            return -1;
        }
        pending.send_with(&mut buf, |packets| link.usb.send(packets));
    }
    0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn fm1_update_poll(ctx: *mut Link<'_>) {
    // SAFETY: valid exclusively for the active call to fm1_update_session.
    unsafe { (*ctx).poll() };
}

#[unsafe(no_mangle)]
extern "C" fn fm1_update_detach() {
    super::super::controller::detach();
    super::super::controller::sync_tx();
    crate::time::wait_cycles(Timers::CRYSTAL_HZ / 100 * 3);
    crate::prepare_reset();
}
