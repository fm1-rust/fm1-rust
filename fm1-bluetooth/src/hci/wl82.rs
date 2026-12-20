// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Bind the HCI controller to the WL82 for the duration of each radio callback.

use super::{Controller, Radio, State};
use crate::bsp::controller_io;
use core::cell::RefCell;
use core::task::Waker;
use fm1::bluetooth as hw;

/// A calibrated WL82 ready to move from CPU0 startup into an interrupt task.
///
/// Only the owned radio and its address cross the task boundary. The task
/// creates the controller and its local borrows on CPU0.
///
/// ```
/// fn require_send<T: Send>() {}
/// require_send::<fm1_bluetooth::hci::PreparedController>();
/// ```
#[derive(Debug)]
pub struct PreparedController {
    port: fm1::Cpu0<hw::Foreground<State>>,
    address: [u8; 6],
}

impl PreparedController {
    /// Recover the idle controller once, on CPU0.
    ///
    /// # Panics
    /// Panics if called on a different core.
    #[must_use]
    pub fn into_controller(self) -> Controller<'static> {
        Controller::new(
            Radio::Wl82(RefCell::new(self.port.into_inner())),
            self.address,
        )
    }
}

impl Controller<'static> {
    /// Start the WL82 in the idle state on CPU0. Configure its random
    /// address through HCI before initiating a connection or active scan.
    /// Call before starting CPU1.
    ///
    /// # Errors
    /// Returns the BSP startup error if the radio cannot be initialized.
    pub fn start(port: hw::BluetoothPort) -> Result<Self, hw::StartError> {
        Self::prepare(port).map(PreparedController::into_controller)
    }

    /// Calibrate during board initialization, before starting audio or CPU1.
    /// Move the result into a CPU0 task that will own the host runner.
    ///
    /// # Errors
    /// Returns the same startup errors as [`Self::start`].
    pub fn prepare(port: hw::BluetoothPort) -> Result<PreparedController, hw::StartError> {
        static STORAGE: hw::Storage<State> = hw::Storage::new(State::new());
        let mut address = [0; 6];
        let port = port.start(&STORAGE, |_, _, addr| address = addr)?;
        Ok(PreparedController {
            port: port.into(),
            address,
        })
    }
}

impl hw::Handler for State {
    fn stop_failed(&mut self) {
        self.stop_failed = true;
    }

    fn stop(&mut self, radio: &mut hw::Radio) {
        if !self.stop_failed {
            self.stop(&mut controller_io(radio));
        }
    }

    fn advertisement(&mut self, _: &mut hw::Radio, pdu: &[u8], rssi: u16) {
        self.advertisement(pdu, rssi);
    }

    fn take_waker(&mut self) -> Option<Waker> {
        self.take_waker()
    }

    fn connection_request(&mut self, radio: &mut hw::Radio, pdu: &[u8]) -> bool {
        self.accept_connection(&mut controller_io(radio), pdu)
    }

    fn central_connected(&mut self, radio: &mut hw::Radio) {
        self.central_connected(&mut controller_io(radio));
    }

    fn receive(&mut self, radio: &mut hw::Radio, pdu: &[u8], plaintext: &mut [u8; 251]) {
        self.receive(&mut controller_io(radio), pdu, plaintext);
    }

    fn transmit<'a>(&mut self, radio: &mut hw::Radio, pdu: &'a mut [u8; 257]) -> Option<&'a [u8]> {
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
