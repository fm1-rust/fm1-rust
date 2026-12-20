// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! The simulated radio and WL82 serialize commands and IRQs through
//! this same controller. Only the link layer can schedule radio packets.

use super::{
    Error, Scan,
    advertising::Advertising,
    events::{Buffer, Events, Packet, Parameters},
    reports::{Report, Reports},
};
use crate::{Radio, stack::controller::Controller};
use bt_hci::{data::AclPacket, param::Error as Status};
use core::task::{Poll, Waker};

pub(super) enum Action {
    Reset,
    Scan(Option<Scan>),
    Advertise(Option<[u8; 6]>),
    Create {
        own: [u8; 6],
        interval: u16,
        window: u16,
        params: Parameters,
    },
    Cancel,
    Disconnect {
        handle: u16,
        reason: u8,
    },
}

pub(super) struct State {
    link: Controller,
    events: Events,
    reports: Reports,
    pub(super) advertising: Advertising,
    pub(super) reader: Option<Waker>,
    // The radio owns the DMA slots until board reset, even after HCI Reset.
    pub(super) stop_failed: bool,
}

impl State {
    pub(super) const fn new() -> Self {
        Self {
            link: Controller::new(),
            events: Events::new(),
            reports: Reports::new(),
            advertising: Advertising::new(),
            reader: None,
            stop_failed: false,
        }
    }

    pub(super) fn scanning(&self) -> bool {
        self.reports.scanning()
    }

    #[cfg(feature = "hci-pairing")]
    pub(super) fn report(&mut self) -> super::SetupReport {
        self.events.admission.report
    }

    #[cfg(feature = "hci-pairing")]
    pub(super) fn require_encryption(&mut self, rx_mtu: Option<u16>) -> Result<(), Error> {
        if self.stop_failed {
            return Err(Error::StopFailed);
        }
        if !self.idle() {
            return Err(Error::Busy);
        }
        self.events.admission.require_encryption(rx_mtu);
        Ok(())
    }

    pub(super) fn idle(&self) -> bool {
        !self.scanning() && self.events.idle()
    }

    pub(super) fn check_radio(&self) -> Result<(), Status> {
        if self.stop_failed {
            return Err(Status::HARDWARE_FAILURE);
        }
        Ok(())
    }

    pub(super) fn masks(&mut self, meta: bool, disconnect: bool) {
        self.events.masks(meta, disconnect);
        self.reports.mask(Some(meta), None);
        if !self.reports.enabled() {
            self.link.scan.clear();
        }
    }

    pub(super) fn le_masks(&mut self, reports: bool, complete: bool, update: bool) {
        self.events.le_masks(complete, update);
        self.reports.mask(None, Some(reports));
        if !self.reports.enabled() {
            self.link.scan.clear();
        }
    }

    pub(super) fn run(&mut self, io: &mut impl Radio, action: Action) -> Result<(), Status> {
        self.check_radio()?;
        match action {
            Action::Reset => self.stop(io),
            Action::Advertise(Some(address)) => {
                if !self.idle() {
                    return Err(Status::CMD_DISALLOWED);
                }
                // The optional pairing policy only supports the central
                // role. Never fall back to an open peripheral link.
                #[cfg(feature = "hci-pairing")]
                if self.events.admission.enabled() {
                    return Err(Status::UNSUPPORTED);
                }
                let interval = self.advertising.interval.ok_or(Status::CMD_DISALLOWED)?;
                self.events.advertising = Some(interval);
                let mut driver = self.link.bind(io, &mut self.events);
                driver.initialize(&address, 1);
                driver.set_advertising_data(
                    self.advertising.data.as_slice(),
                    self.advertising.response.as_slice(),
                );
                driver.advertise_with(interval);
            }
            Action::Advertise(None) => {
                // A late disable after Connection Complete must leave the
                // established connection alone.
                if self.events.advertising.take().is_some() {
                    self.link.bind(io, &mut self.events).stop();
                }
            }
            Action::Scan(scan) => {
                if scan.is_some() && !self.idle() {
                    return Err(Status::CMD_DISALLOWED);
                }
                self.scan(io, scan);
            }
            Action::Create {
                own,
                interval,
                window,
                params,
            } => {
                if !self.idle() {
                    return Err(Status::CMD_DISALLOWED);
                }
                let mut driver = self.link.bind(io, &mut self.events);
                driver.initialize(&own, 1);
                if !driver.initiate_with(
                    &params.peer,
                    params.random,
                    interval,
                    window,
                    params.interval,
                    params.timeout,
                ) {
                    return Err(Status::CMD_DISALLOWED);
                }
                self.events.begin(params);
            }
            Action::Cancel => {
                if !self.events.initiating() || self.events.advertising.is_some() {
                    return Err(Status::CMD_DISALLOWED);
                }
                // The radio may have sent CONNECT_IND already. Stop the
                // scheduled events too if no packet established the link.
                self.link.bind(io, &mut self.events).stop();
                self.events.cancel();
            }
            Action::Disconnect { handle, reason } => {
                self.events.closing(handle)?;
                self.link.bind(io, &mut self.events).disconnect(reason);
            }
        }
        Ok(())
    }

    fn scan(&mut self, io: &mut impl Radio, config: Option<Scan>) {
        if self.scanning() {
            io.scan_stop();
        }
        self.link.scan.clear();
        self.reports.configure(config);
        if let Some(scan) = config {
            io.scan_start(scan);
        }
    }

    pub(super) fn stop(&mut self, io: &mut impl Radio) {
        self.scan(io, None);
        self.events.advertising = None;
        self.advertising = Advertising::new();
        self.link.bind(io, &mut self.events).stop();
        self.events.reset();
        self.reports = Reports::new();
    }

    pub(super) fn write(&mut self, packet: &AclPacket<'_>) -> Result<(), Error> {
        if self.stop_failed {
            return Err(Error::StopFailed);
        }
        self.events.write(&mut self.link, packet)
    }

    pub(super) fn take_waker(&mut self) -> Option<Waker> {
        if self.stop_failed || self.events.pending() || !self.link.scan.is_empty() {
            return self.reader.take();
        }
        None
    }

    pub(super) fn poll_packet(
        &mut self,
        buf: &mut Buffer,
        reader: &mut Option<Waker>,
    ) -> Poll<Result<Packet, Error>> {
        // A failed stop takes priority over queued reports and completions
        // from the interrupted link. No further interrupt is guaranteed.
        if self.stop_failed {
            return Poll::Ready(Err(Error::StopFailed));
        }
        if let Some(packet) = self.events.take(buf) {
            return Poll::Ready(Ok(packet));
        }
        let mut pdu = [0; 39];
        if self.link.scan.take(&mut pdu).is_some() {
            return Poll::Ready(Ok(Packet::Report(Report(pdu))));
        }
        core::mem::swap(reader, &mut self.reader);
        Poll::Pending
    }

    pub(super) fn advertisement(&mut self, pdu: &[u8], rssi: u16) {
        self.reports.advertisement(&mut self.link.scan, pdu, rssi);
    }

    pub(super) fn central_connected(&mut self, io: &mut impl Radio) {
        self.link.bind(io, &mut self.events).central_connected();
    }

    pub(super) fn accept_connection(&mut self, io: &mut impl Radio, pdu: &[u8]) -> bool {
        self.link.bind(io, &mut self.events).connection_request(pdu)
    }

    pub(super) fn receive(&mut self, io: &mut impl Radio, pdu: &[u8], plaintext: &mut [u8; 251]) {
        self.link.bind(io, &mut self.events).receive(pdu, plaintext);
        self.events.establish(&self.link);
    }

    pub(super) fn transmit<'a>(
        &mut self,
        io: &mut impl Radio,
        pdu: &'a mut [u8; 257],
    ) -> Option<&'a [u8]> {
        self.link.bind(io, &mut self.events).transmit(pdu)
    }

    pub(super) fn tx_pending(&self) -> bool {
        self.link.tx_pending()
    }

    pub(super) fn tx_acked(&mut self, io: &mut impl Radio) {
        self.link.bind(io, &mut self.events).tx_acked();
    }

    pub(super) fn event_end(&mut self, io: &mut impl Radio, counter: u16, received: bool) {
        self.link
            .bind(io, &mut self.events)
            .event_end(counter, received);
    }
}
