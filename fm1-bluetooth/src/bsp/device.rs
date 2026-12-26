// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Bind the BLE stack and MIDI queues to the FM-1 radio for each operation.

use super::{EventPacket, Link, Queues, Received, StartError};
use crate::{
    CentralFailure, Connection, ConnectionUpdate, Encryption, LinkEvent, Pairing, Peer, Radio,
    Role, Scan, Session, Stack,
};
use core::fmt;
use fm1::bluetooth as hw;

// The BSP serializes foreground access with both radio interrupts. Only
// protocol state and the queues need to persist between radio callbacks.
struct Controller {
    stack: Stack,
    queues: Queues,
    pairing: Pairing,
}

struct Io<'a> {
    radio: &'a mut hw::Radio,
    queues: Option<&'a mut Queues>,
    pairing: Pairing,
}

// An HCI host owns its own queues and pairing policy. Borrow the same
// WL82 operations without constructing a MIDI endpoint or its buffers.
#[cfg(feature = "hci")]
pub(crate) fn controller_io(radio: &mut hw::Radio) -> impl Radio + '_ {
    Io {
        radio,
        queues: None,
        pairing: Pairing::Disabled,
    }
}

impl Controller {
    // The fault callback can run on the interrupt stack. Leave the protocol
    // buffers in place and hide the old session until the board resets.
    fn live_stack(&self) -> Option<&Stack> {
        (self.queues.link != Link::StopFailed).then_some(&self.stack)
    }

    fn report<'a>(&mut self, pdu: &'a mut [u8; 39]) -> Option<&'a [u8]> {
        if self.queues.link != Link::Scanning {
            return None;
        }
        self.stack.report(pdu).map(|(packet, _)| packet)
    }

    fn with<R>(&mut self, radio: &mut hw::Radio, f: impl FnOnce(Session<'_, Io<'_>>) -> R) -> R {
        let mut io = Io {
            radio,
            queues: Some(&mut self.queues),
            pairing: self.pairing,
        };
        f(self.stack.bind(&mut io))
    }
}

pub(super) struct Foreground(hw::Foreground<Controller>);

impl fmt::Debug for Foreground {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Foreground").finish_non_exhaustive()
    }
}

pub(super) fn start(
    port: hw::BluetoothPort,
    addr: &mut [u8; 6],
    role: Role,
    pairing: Pairing,
) -> Result<Foreground, StartError> {
    static STORAGE: hw::Storage<Controller> = hw::Storage::new(Controller {
        stack: Stack::new(),
        queues: Queues::new(),
        pairing: Pairing::Disabled,
    });

    port.start(&STORAGE, |controller, radio, address| {
        *addr = address;
        controller.pairing = pairing;
        if role == Role::Central {
            controller.queues.idle = Link::Scanning;
            controller.queues.transition(Link::Scanning);
        }
        controller.with(radio, |mut session| session.start(&address, role));
    })
    .map(Foreground)
}

impl Foreground {
    pub(super) fn aes_status(&mut self) -> Option<(u32, Option<hw::aes::Error>)> {
        self.0.with(|_, r| r.packet_aes().map(|a| a.status()))
    }

    pub(super) fn with_queues<R>(&mut self, f: impl FnOnce(&mut Queues) -> R) -> R {
        self.0.poll(|c| f(&mut c.queues))
    }

    pub(super) fn link(&self) -> Link {
        self.0.read(|c| c.queues.link)
    }

    pub(super) fn report<'a>(&mut self, pdu: &'a mut [u8; 39]) -> Option<&'a [u8]> {
        self.0.poll(|c| c.report(pdu))
    }

    pub(super) fn connect(&mut self, peer: Peer) -> bool {
        self.0.with(|controller, radio| {
            // A successful protocol transition can still fail to stop the
            // scan or to reopen the link for initiation in the same call.
            controller.queues.link == Link::Scanning
                && controller.with(radio, |mut session| session.connect(peer))
                && !radio.stop_failed()
        })
    }

    pub(super) fn cancel(&mut self) {
        self.0.with(|controller, radio| {
            if controller.queues.link != Link::StopFailed {
                controller.with(radio, |mut session| session.cancel());
            }
        });
    }

    pub(super) fn failure(&self) -> Option<(CentralFailure, u8)> {
        self.0.read(|c| c.live_stack().and_then(Stack::failure))
    }

    pub(super) fn encryption(&self) -> Encryption {
        self.0.read(|c| {
            c.live_stack()
                .map_or_else(Encryption::default, Stack::encryption)
        })
    }

    pub(super) fn passkey(&self) -> Option<u32> {
        self.0.read(|c| c.live_stack().and_then(Stack::passkey))
    }
}

impl hw::Handler for Controller {
    fn stop_failed(&mut self) {
        self.queues.transition(Link::StopFailed);
    }

    fn stop(&mut self, radio: &mut hw::Radio) {
        if self.queues.link != Link::StopFailed {
            self.with(radio, |mut session| session.stop());
        }
    }

    fn advertisement(&mut self, radio: &mut hw::Radio, pdu: &[u8], rssi: u16) {
        self.with(radio, |mut session| session.advertisement(pdu, rssi));
    }

    fn connection_request(&mut self, radio: &mut hw::Radio, pdu: &[u8]) -> bool {
        self.with(radio, |mut session| session.connection_request(pdu))
    }

    fn central_connected(&mut self, radio: &mut hw::Radio) {
        self.with(radio, |mut session| session.central_connected());
    }

    fn transmit<'a>(&mut self, radio: &mut hw::Radio, pdu: &'a mut [u8; 257]) -> Option<&'a [u8]> {
        self.with(radio, |mut session| session.transmit(pdu))
    }

    fn tx_pending(&mut self, radio: &mut hw::Radio) -> bool {
        self.with(radio, |session| session.tx_pending())
    }

    fn tx_acked(&mut self, radio: &mut hw::Radio) {
        self.with(radio, |mut session| session.tx_acked());
    }

    fn receive(&mut self, radio: &mut hw::Radio, pdu: &[u8], plaintext: &mut [u8; 251]) {
        self.with(radio, |mut session| session.receive(pdu, plaintext));
    }

    fn event_end(&mut self, radio: &mut hw::Radio, counter: u16, received: bool) {
        self.with(radio, |mut session| session.event_end(counter, received));
    }
}

fn connection(conn: &Connection) -> hw::Connection {
    hw::Connection {
        aa: conn.aa,
        crc_init: conn.crc_init,
        win_size: conn.win_size,
        win_offset: conn.win_offset,
        interval: conn.interval,
        latency: conn.latency,
        timeout: conn.timeout,
        chm: conn.chm,
        hop: conn.hop,
        sca: conn.sca,
    }
}

impl Radio for Io<'_> {
    fn with_aes<T>(
        &mut self,
        key: &[u8; 16],
        op: impl FnOnce(&mut dyn FnMut(&[u8; 16]) -> Option<[u8; 16]>) -> T,
    ) -> Option<T> {
        self.radio.packet_aes()?.with_aes(key, op)
    }

    fn pairing(&self) -> Pairing {
        self.pairing
    }

    fn link(&mut self, event: LinkEvent) {
        if let Some(queues) = &mut self.queues {
            queues.transition(match event {
                LinkEvent::Idle => queues.idle,
                LinkEvent::Connecting => Link::Connecting,
                LinkEvent::Connected => Link::Connected,
                LinkEvent::Ready => Link::Ready,
            });
        }
    }

    fn midi_peek(&self) -> Option<(EventPacket, u32)> {
        self.queues.as_deref().and_then(Queues::peek)
    }

    fn midi_pop(&mut self) {
        if let Some(queues) = &mut self.queues {
            queues.pop();
        }
    }

    fn midi_in(&mut self, event: Received) {
        if let Some(queues) = &mut self.queues {
            queues.incoming(event);
        }
    }

    fn time_us(&self) -> u32 {
        self.radio.time_us()
    }

    fn rand(&self, out: &mut [u8]) {
        self.radio.rand(out);
    }

    fn adv_start(&mut self, adv: &[u8], scan_rsp: &[u8], interval: u16, channels: u8) {
        self.radio.adv_start(adv, scan_rsp, interval, channels);
    }

    fn adv_stop(&mut self) {
        self.radio.adv_stop();
    }

    fn scan_start(&mut self, scan: Scan) {
        self.radio.scan_start(hw::Scan {
            interval: scan.interval,
            window: scan.window,
            active: scan.active,
            address: scan.address,
            random: scan.random,
        });
    }

    fn scan_stop(&mut self) {
        self.radio.scan_stop();
    }

    fn init_start(&mut self, interval: u16, window: u16, cind: &[u8; 36], conn: &Connection) {
        self.radio
            .init_start(interval, window, cind, &connection(conn));
    }

    fn init_stop(&mut self) {
        self.radio.init_stop();
    }

    fn conn_start(&mut self, conn: &Connection) {
        self.radio.conn_start(&connection(conn));
    }

    fn conn_stop(&mut self) {
        self.radio.conn_stop();
    }

    fn conn_update(&mut self, update: &ConnectionUpdate) {
        self.radio.conn_update(&hw::ConnectionUpdate {
            win_size: update.win_size,
            win_offset: update.win_offset,
            interval: update.interval,
            latency: update.latency,
            timeout: update.timeout,
            instant: update.instant,
        });
    }

    fn chmap_update(&mut self, map: &[u8; 5], instant: u16) {
        self.radio.chmap_update(map, instant);
    }
}

#[test]
fn failed_scan_stop_hides_queued_reports_and_the_old_session() {
    let mut controller = Controller {
        stack: Stack::new(),
        queues: Queues::new(),
        pairing: Pairing::Disabled,
    };
    controller.queues.transition(Link::Scanning);
    let mut radio = crate::stack::simulation::Radio::new();
    let mut session = controller.stack.bind(&mut radio);
    session.start(&[1, 2, 3, 4, 5, 0xc0], Role::Central);
    let adv = [0x40, 6, 6, 5, 4, 3, 2, 0xc0];
    session.advertisement(&adv, 100);
    session.advertisement(&adv, 100);
    let mut pdu = [0; 39];
    assert_eq!(controller.report(&mut pdu), Some(adv.as_slice()));

    hw::Handler::stop_failed(&mut controller);
    assert_eq!(controller.queues.link, Link::StopFailed);
    assert!(controller.report(&mut pdu).is_none());
    assert!(controller.live_stack().is_none());
}
