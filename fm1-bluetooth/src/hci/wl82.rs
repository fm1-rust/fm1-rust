// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Bind the HCI central to the WL82 for the duration of each radio callback.

use super::{Controller, Radio, State};
use crate::bsp::controller_io;
use core::cell::RefCell;
use core::task::Waker;
use fm1::bluetooth as hw;

impl Controller<'static> {
    /// Start the WL82 in the idle state on CPU0. Configure its random
    /// address through HCI before initiating a connection or active scan.
    /// Call before starting CPU1. Link with `-Tfm1.ld -Tfm1-xip-ram.x`.
    ///
    /// # Errors
    /// Returns the BSP startup error if the radio cannot be initialized.
    pub fn start(port: hw::BluetoothPort) -> Result<Self, hw::StartError> {
        static STORAGE: hw::Storage<State> = hw::Storage::new(State::new());
        let mut address = [0; 6];
        let port = port.start(&STORAGE, |_, _, addr| address = addr)?;
        Ok(Self::new(Radio::Wl82(RefCell::new(port)), address))
    }
}

impl hw::Handler for State {
    fn stop(&mut self, radio: &mut hw::Radio) {
        self.stop(&mut controller_io(radio));
    }

    fn advertisement(&mut self, _: &mut hw::Radio, pdu: &[u8], rssi: u16) {
        self.advertisement(pdu, rssi);
    }

    fn take_waker(&mut self) -> Option<Waker> {
        self.take_waker()
    }

    // This HCI controller only initiates connections as a central.
    fn connection_request(&mut self, _: &mut hw::Radio, _: &[u8]) -> bool {
        false
    }

    fn central_connected(&mut self, radio: &mut hw::Radio) {
        self.central_connected(&mut controller_io(radio));
    }

    fn receive(&mut self, radio: &mut hw::Radio, pdu: &[u8], plaintext: &mut [u8; 251]) {
        self.receive(&mut controller_io(radio), pdu, plaintext);
    }

    fn transmit(&mut self, radio: &mut hw::Radio, pdu: &mut [u8; 257]) -> u16 {
        self.transmit(&mut controller_io(radio), pdu)
    }

    fn tx_pending(&mut self, _: &mut hw::Radio) -> bool {
        State::tx_pending(self)
    }

    fn tx_acked(&mut self, radio: &mut hw::Radio) {
        self.tx_acked(&mut controller_io(radio));
    }

    fn event_end(&mut self, radio: &mut hw::Radio, counter: u16, received: bool) {
        self.event_end(&mut controller_io(radio), counter, received);
    }
}
