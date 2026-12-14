// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! The scanner owns just a report queue and a wakeup slot in static RAM.

use super::{Controller, Radio, Reports, Scan};
use core::cell::RefCell;
use core::task::Waker;
use fm1::bluetooth as hw;

impl Controller<'static> {
    /// Start the WL82 in the idle state on CPU0. Configure its random
    /// address and scan parameters through HCI before enabling the scanner.
    /// Call before starting CPU1. Link with `-Tfm1.ld -Tfm1-xip-ram.x`.
    ///
    /// # Errors
    /// Returns the BSP startup error if the radio cannot be initialized.
    pub fn start(port: hw::BluetoothPort) -> Result<Self, hw::StartError> {
        static STORAGE: hw::Storage<Reports> = hw::Storage::new(Reports::new());
        let mut address = [0; 6];
        let port = port.start(&STORAGE, |_, _, addr| address = addr)?;
        Ok(Self::new(Radio::Wl82(RefCell::new(port)), address))
    }
}

impl Reports {
    pub(super) fn scan_radio(&mut self, radio: &mut hw::Radio, config: Option<Scan>) {
        if self.scanning() {
            radio.scan_stop();
        }
        self.configure(config);
        if let Some(scan) = config {
            radio.scan_start(
                scan.interval,
                scan.window,
                u8::from(scan.active),
                1,
                &scan.address,
            );
        }
    }
}

impl hw::Handler for Reports {
    fn stop(&mut self, radio: &mut hw::Radio) {
        self.scan_radio(radio, None);
    }

    fn advertisement(&mut self, _: &mut hw::Radio, pdu: &[u8], rssi: u16) {
        self.advertisement(pdu, rssi);
    }

    fn take_waker(&mut self) -> Option<Waker> {
        self.take_waker()
    }

    // An observer never advertises, initiates, or accepts a connection.
    fn connection_request(&mut self, _: &mut hw::Radio, _: &[u8]) -> bool {
        false
    }
    fn central_connected(&mut self, _: &mut hw::Radio) {}
    fn receive(&mut self, _: &mut hw::Radio, _: &[u8], _: &mut [u8; 251]) {}
    fn transmit(&mut self, _: &mut hw::Radio, _: &mut [u8; 257]) -> u16 {
        0
    }
    fn tx_pending(&mut self, _: &mut hw::Radio) -> bool {
        false
    }
    fn tx_acked(&mut self, _: &mut hw::Radio) {}
    fn event_end(&mut self, _: &mut hw::Radio, _: u16, _: bool) {}
}
