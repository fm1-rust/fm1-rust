// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! One direct LE connection, with separate storage for lifecycle events,
//! transmit credits, and received fragments. A burst of ACL data must never
//! displace a completion or leave the host waiting for a disconnection.

use super::{Error, reports::Report};
use crate::stack::controller::{ACL_COUNT, ACL_SIZE, Controller, Event, Host};
use bt_hci::{
    ControllerToHostPacket,
    data::{AclBroadcastFlag, AclPacket, AclPacketBoundary},
    event::{EventKind, EventPacket},
    param::{ConnHandle, Error as Status},
};

pub(super) const MAX_PACKET: usize = ACL_SIZE as usize;
pub(super) type Buffer = [u8; MAX_PACKET];

#[derive(Clone, Copy, Default)]
pub(super) struct Parameters {
    pub(super) peer: [u8; 6],
    pub(super) random: bool,
    pub(super) peripheral: bool,
    pub(super) interval: u16,
    pub(super) latency: u16,
    pub(super) timeout: u16,
    pub(super) sca: u8,
}

// Format HCI events after releasing the radio. The only large copy in a
// masked read is a single ACL fragment directly into the reader's buffer.
pub(super) enum Packet {
    Report(Report),
    Complete(u16, u8, Parameters),
    Updated(u16, Parameters),
    Disconnected(u16, u8),
    CompletedPackets(u16, u8),
    Acl(u16, bool, usize),
}

impl Packet {
    pub(super) fn borrow(self, buf: &mut Buffer) -> ControllerToHostPacket<'_> {
        // Core Vol 4, Part E, 7.7.65.1 and 7.7.65.3. LE events include
        // the subevent byte. Role 0 is central and 1 is peripheral.
        let (kind, len) = match self {
            Self::Report(report) => return ControllerToHostPacket::Event(report.event(buf)),
            Self::Complete(handle, status, p) => {
                let [lo, hi] = handle.to_le_bytes();
                buf[..6].copy_from_slice(&[
                    1,
                    status,
                    lo,
                    hi,
                    u8::from(p.peripheral),
                    u8::from(p.random),
                ]);
                buf[6..12].copy_from_slice(&p.peer);
                buf[12..14].copy_from_slice(&p.interval.to_le_bytes());
                buf[14..16].copy_from_slice(&p.latency.to_le_bytes());
                buf[16..18].copy_from_slice(&p.timeout.to_le_bytes());
                buf[18] = p.sca;
                (EventKind::Le, 19)
            }
            Self::Updated(handle, p) => {
                let [lo, hi] = handle.to_le_bytes();
                buf[..4].copy_from_slice(&[3, 0, lo, hi]);
                buf[4..6].copy_from_slice(&p.interval.to_le_bytes());
                buf[6..8].copy_from_slice(&p.latency.to_le_bytes());
                buf[8..10].copy_from_slice(&p.timeout.to_le_bytes());
                (EventKind::Le, 10)
            }
            // Core Vol 4, Part E, 7.7.5 and 7.7.19. The count is for one
            // handle and cannot exceed the four advertised ACL buffers.
            Self::Disconnected(handle, reason) => {
                let [lo, hi] = handle.to_le_bytes();
                buf[..4].copy_from_slice(&[0, lo, hi, reason]);
                (EventKind::DisconnectionComplete, 4)
            }
            Self::CompletedPackets(handle, count) => {
                let [lo, hi] = handle.to_le_bytes();
                buf[..5].copy_from_slice(&[1, lo, hi, count, 0]);
                (EventKind::NumberOfCompletedPackets, 5)
            }
            Self::Acl(handle, start, len) => {
                // LE uses different first-fragment flags in each direction
                // (Core Vol 4, Part E, 5.4.2). Never add another L2CAP header.
                let boundary = if start {
                    AclPacketBoundary::FirstFlushable
                } else {
                    AclPacketBoundary::Continuing
                };
                return ControllerToHostPacket::Acl(AclPacket::new(
                    ConnHandle::new(handle),
                    boundary,
                    AclBroadcastFlag::PointToPoint,
                    &buf[..len],
                ));
            }
        };
        ControllerToHostPacket::Event(EventPacket {
            kind,
            data: &buf[..len],
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Initiating,
    Connected,
    Closing,
}

struct Fragment {
    data: Buffer,
    len: usize,
    start: bool,
}

// The host does not enable controller-to-host flow control. Buffer a
// bounded burst. If it overflows, terminate the link instead of silently
// joining the next continuation to a truncated L2CAP packet.
const RX_DEPTH: usize = 4;

pub(super) struct Events {
    #[cfg(feature = "hci-pairing")]
    pub(super) admission: crate::stack::Admission,
    #[cfg(feature = "hci-pairing")]
    att_pending: u8,
    phase: Phase,
    // Keep the advertising interval until the central's first packet so
    // a failed connection attempt can resume the same advertising session.
    pub(super) advertising: Option<u16>,
    handle: u16,
    params: Parameters,
    // The main LE Meta mask defaults to off. The LE mask initially allows
    // connection complete and connection update complete.
    meta: bool,
    mask_complete: bool,
    mask_update: bool,
    mask_disconnect: bool,
    complete: Option<(u8, Parameters)>,
    disconnected: Option<u8>,
    updated: bool,
    outstanding: u8,
    completed: u8,
    rx: [Fragment; RX_DEPTH],
    read: usize,
    write: usize,
}

impl Events {
    pub(super) const fn new() -> Self {
        Self {
            #[cfg(feature = "hci-pairing")]
            admission: crate::stack::Admission::new(),
            #[cfg(feature = "hci-pairing")]
            att_pending: 0,
            phase: Phase::Idle,
            advertising: None,
            handle: 0,
            params: Parameters {
                peer: [0; 6],
                random: false,
                peripheral: false,
                interval: 0,
                latency: 0,
                timeout: 0,
                sca: 0,
            },
            meta: false,
            mask_complete: false,
            mask_update: false,
            mask_disconnect: false,
            complete: None,
            disconnected: None,
            updated: false,
            outstanding: 0,
            completed: 0,
            rx: [const {
                Fragment {
                    data: [0; MAX_PACKET],
                    len: 0,
                    start: false,
                }
            }; RX_DEPTH],
            read: 0,
            write: 0,
        }
    }

    pub(super) fn masks(&mut self, meta: bool, disconnect: bool) {
        self.meta = meta;
        self.mask_disconnect = !disconnect;
        if !meta {
            self.complete = None;
            self.updated = false;
        }
        if !disconnect {
            self.disconnected = None;
        }
    }

    pub(super) fn le_masks(&mut self, complete: bool, update: bool) {
        self.mask_complete = !complete;
        self.mask_update = !update;
        if !complete {
            self.complete = None;
        }
        if !update {
            self.updated = false;
        }
    }

    pub(super) fn idle(&self) -> bool {
        self.phase == Phase::Idle && self.advertising.is_none() && !self.pending()
    }

    pub(super) fn initiating(&self) -> bool {
        self.phase == Phase::Initiating
    }

    pub(super) fn begin(&mut self, params: Parameters) {
        #[cfg(feature = "hci-pairing")]
        {
            self.admission.report = Default::default();
            self.att_pending = 0;
        }
        self.params = params;
        self.phase = Phase::Initiating;
        // Do not immediately reuse the previous handle. 0x0eff is the
        // highest connection handle permitted by HCI.
        self.handle = if self.handle == 0x0eff {
            1
        } else {
            self.handle.wrapping_add(1)
        };
    }

    pub(super) fn cancel(&mut self) {
        // LE Create Connection Cancel completes the outstanding Create
        // with Unknown Connection Identifier (Core Vol 4, E, 7.8.13).
        self.phase = Phase::Idle;
        self.complete = (self.meta && !self.mask_complete).then_some((0x02, self.params));
    }

    pub(super) fn closing(&mut self, handle: u16) -> Result<(), Status> {
        if self.handle != handle || matches!(self.phase, Phase::Idle | Phase::Initiating) {
            return Err(Status::UNKNOWN_CONN_IDENTIFIER);
        }
        if self.phase == Phase::Closing {
            return Err(Status::CMD_DISALLOWED);
        }
        self.phase = Phase::Closing;
        Ok(())
    }

    // CONNECT_IND alone does not guarantee a working link.
    // Publish the handle on the first successful event, before any data.
    pub(super) fn establish(&mut self, link: &Controller) {
        #[cfg(feature = "hci-pairing")]
        if !self.admission.ready() {
            return;
        }
        if self.initiating() && link.established() {
            self.advertising = None;
            self.phase = Phase::Connected;
            self.complete = (self.meta && !self.mask_complete).then_some((0, self.params));
            // take() always delivers Connection Complete before ACL.
            // There is no queued host data while admission is pending.
            #[cfg(feature = "hci-pairing")]
            if let Some(request) = self.admission.mtu_request.take() {
                self.queue(true, &request);
            }
        }
    }

    fn queue(&mut self, start: bool, payload: &[u8]) {
        let fragment = &mut self.rx[self.write % RX_DEPTH];
        fragment.start = start;
        fragment.data[..payload.len()].copy_from_slice(payload);
        fragment.len = payload.len();
        self.write = self.write.wrapping_add(1);
    }

    fn clear_data(&mut self) {
        self.outstanding = 0;
        self.completed = 0;
        self.read = self.write;
        self.updated = false;
    }

    pub(super) fn reset(&mut self) {
        #[cfg(feature = "hci-pairing")]
        self.admission.reset();
        self.clear_data();
        self.phase = Phase::Idle;
        self.complete = None;
        self.disconnected = None;
        self.masks(false, true);
        self.le_masks(true, true);
    }

    pub(super) fn write(
        &mut self,
        link: &mut Controller,
        acl: &AclPacket<'_>,
    ) -> Result<(), Error> {
        if self.phase != Phase::Connected || acl.handle().into_inner() != self.handle {
            return Err(Error::Disconnected);
        }
        if acl.broadcast_flag() != AclBroadcastFlag::PointToPoint {
            return Err(Error::Unsupported);
        }
        let start = match acl.boundary_flag() {
            AclPacketBoundary::FirstNonFlushable => true,
            AclPacketBoundary::Continuing => false,
            _ => return Err(Error::Unsupported),
        };
        if !(1..=MAX_PACKET).contains(&acl.data().len()) {
            return Err(Error::InvalidLength);
        }
        if self.outstanding >= ACL_COUNT || !link.send_acl(start, acl.data()) {
            return Err(Error::NoCredits);
        }
        self.outstanding = self.outstanding.saturating_add(1);
        // ACKs arrive in order. A completed packet can still be waiting
        // in the HCI event queue, so exclude those from the distance.
        #[cfg(feature = "hci-pairing")]
        if start
            && self.admission.report.tx_att.is_none()
            && let &[_, _, 4, 0, op, ..] = acl.data()
        {
            self.admission.report.tx_att = Some(op);
            self.att_pending = self.outstanding.saturating_sub(self.completed);
        }
        Ok(())
    }

    pub(super) fn pending(&self) -> bool {
        self.complete.is_some()
            || self.disconnected.is_some()
            || self.updated
            || self.completed != 0
            || self.read != self.write
    }

    pub(super) fn take(&mut self, buf: &mut Buffer) -> Option<Packet> {
        let handle = self.handle;
        if let Some((status, params)) = self.complete.take() {
            return Some(Packet::Complete(handle, status, params));
        }
        if let Some(reason) = self.disconnected.take() {
            return Some(Packet::Disconnected(handle, reason));
        }
        if core::mem::take(&mut self.updated) {
            return Some(Packet::Updated(handle, self.params));
        }
        if self.completed != 0 {
            let count = core::mem::take(&mut self.completed);
            self.outstanding = self.outstanding.saturating_sub(count);
            return Some(Packet::CompletedPackets(handle, count));
        }
        if self.read == self.write {
            return None;
        }
        let fragment = &self.rx[self.read % RX_DEPTH];
        buf[..fragment.len].copy_from_slice(&fragment.data[..fragment.len]);
        #[cfg(feature = "hci-pairing")]
        if fragment.start
            && let [_, _, cid, 0, op, ..] = buf[..fragment.len]
        {
            let report = &mut self.admission.report;
            match cid {
                4 => {
                    report.rx_att.get_or_insert(op);
                }
                5 => {
                    report.rx_signal.get_or_insert(op);
                }
                6 => {
                    report.rx_smp.get_or_insert(op);
                }
                _ => {}
            }
        }
        self.read = self.read.wrapping_add(1);
        Some(Packet::Acl(handle, fragment.start, fragment.len))
    }
}

impl<R: crate::Radio> Host<R> for Events {
    fn event(&mut self, link: &mut Controller, radio: &mut R, event: Event<'_>) {
        #[cfg(feature = "hci-pairing")]
        if let Err(error) = self.admission.event(link, radio, &event) {
            if error == super::SetupError::Hardware {
                return link.bind(radio, self).aes_fault();
            }
            link.bind(radio, self).disconnect(0x05); // Authentication failure
            return;
        }
        match event {
            Event::Connected => {
                if self.advertising.is_some() {
                    let (peer, random) = link.peer_address();
                    self.begin(Parameters {
                        peer,
                        random,
                        peripheral: true,
                        interval: link.interval(),
                        latency: link.latency(),
                        timeout: link.timeout(),
                        sca: link.clock_accuracy(),
                    });
                }
            }
            Event::ConnectionEventEnd => {
                self.establish(link);
                if self.phase == Phase::Connected
                    && (self.params.interval != link.interval()
                        || self.params.latency != link.latency()
                        || self.params.timeout != link.timeout())
                {
                    self.params.interval = link.interval();
                    self.params.latency = link.latency();
                    self.params.timeout = link.timeout();
                    self.updated = self.meta && !self.mask_update;
                }
            }
            Event::Disconnected(cause) => {
                let reason = cause.code();
                // Disconnection releases every outstanding buffer. A later
                // Number Of Completed Packets would credit the wrong link.
                self.clear_data();
                if self.initiating() && self.params.peripheral {
                    // No handle reached the host. An explicit disable or
                    // reset clears the interval before closing the link.
                    self.phase = Phase::Idle;
                    if let Some(interval) = self.advertising {
                        link.bind(radio, self).advertise_with(interval);
                    }
                    return;
                }
                if self.initiating() {
                    // Zero denotes a successful Connection Complete. A
                    // termination before handoff must never supply that status.
                    let reason = if reason == 0 { 0x3e } else { reason };
                    self.complete =
                        (self.meta && !self.mask_complete).then_some((reason, self.params));
                } else if !self.mask_disconnect {
                    self.disconnected = Some(reason);
                }
                self.phase = Phase::Idle;
            }
            Event::Data { start, payload } => {
                self.establish(link);
                if self.phase != Phase::Connected {
                    return;
                }
                if self.write.wrapping_sub(self.read) == RX_DEPTH {
                    self.read = self.write;
                    self.phase = Phase::Closing;
                    link.bind(radio, self).disconnect(0x13);
                    return;
                }
                self.queue(start, payload);
            }
            Event::AclCompleted => {
                #[cfg(feature = "hci-pairing")]
                if self.att_pending != 0 {
                    self.att_pending = self.att_pending.saturating_sub(1);
                    self.admission.report.acknowledged = self.att_pending == 0;
                }
                self.completed = self.completed.saturating_add(1);
            }
            Event::Encryption(_) => {}
        }
    }

    fn key(&self, _: &[u8; 8], _: u16) -> Option<[u8; 16]> {
        None
    }
    fn encryption_allowed(&self, _: &R) -> bool {
        #[cfg(feature = "hci-pairing")]
        {
            self.admission.enabled()
        }
        #[cfg(not(feature = "hci-pairing"))]
        {
            false
        }
    }
}
