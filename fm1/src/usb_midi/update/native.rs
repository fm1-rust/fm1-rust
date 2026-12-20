// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Leo Kuroshita (@kurogedelic), Hügelton Instruments
//! Synchronous M-UPGRADE reads on the USB session that requested the install.

#![forbid(unsafe_code)]

use super::{MidiDevice, OtaFrame, PacketBuffer, SysExPackets, ota_payload, stage::Host, wire};
use crate::time::{Timers, cycles};
use core::ops::Range;

pub(super) struct Link<'a> {
    usb: &'a mut MidiDevice,
    session: Option<u32>,
    idle: &'a mut dyn FnMut(),
    start: u32,
    frame: OtaFrame,
    batch: PacketBuffer,
    pending: Range<usize>,
}

impl<'a> Link<'a> {
    pub(super) fn new(usb: &'a mut MidiDevice, idle: &'a mut dyn FnMut()) -> Self {
        Self {
            session: usb.session(),
            usb,
            idle,
            start: cycles(),
            frame: OtaFrame::new(),
            batch: PacketBuffer::default(),
            pending: 0..0,
        }
    }

    fn poll(&mut self) -> Result<(), ()> {
        self.usb.poll();
        (self.idle)();
        // TIMER4 wraps after about 179 seconds. Measure elapsed cycles
        // from the original start, including retries and identity replies.
        if self.usb.session() != self.session
            || cycles().wrapping_sub(self.start) >= 120 * Timers::CRYSTAL_HZ
        {
            return Err(());
        }
        Ok(())
    }

    fn send(&mut self, frame: &[u8]) -> Result<(), ()> {
        let mut pending = SysExPackets::new(frame).ok_or(())?;
        let mut buf = PacketBuffer::default();
        let start = cycles();
        while pending.len() != 0 {
            self.poll()?;
            if cycles().wrapping_sub(start) >= Timers::CRYSTAL_HZ {
                return Err(());
            }
            pending.send_with(&mut buf, |packets| self.usb.send(packets));
        }
        Ok(())
    }

    fn receive(&mut self, address: u32, dst: &mut [u8]) -> Option<wire::Reply> {
        if self.pending.is_empty() {
            self.pending = 0..self.usb.receive(&mut self.batch).len();
        }
        // A query and the beginning of a read reply can share a USB batch.
        // Leave its suffix pending while we send the identity.
        for i in self.pending.by_ref() {
            if let Some(payload) = ota_payload(&mut self.frame, self.batch[i])
                && let Some(reply) = wire::decode(payload, address, dst)
            {
                return Some(reply);
            }
        }
        None
    }
}

impl Host for Link<'_> {
    fn read(&mut self, address: u32, dst: &mut [u8]) -> Result<(), ()> {
        let request = wire::request(address, u16::try_from(dst.len()).map_err(|_| ())?);
        for _ in 0..3 {
            self.send(&request)?;
            let start = cycles();
            while cycles().wrapping_sub(start) < 5 * Timers::CRYSTAL_HZ {
                self.poll()?;
                match self.receive(address, dst) {
                    Some(wire::Reply::Data) => return Ok(()),
                    Some(wire::Reply::Identity) => self.send(&wire::IDENTITY)?,
                    None => (),
                }
            }
        }
        Err(())
    }
}
