// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connect through TrouBLE and check both directions of the HCI ACL path.

use super::{Reports, Scanner, Status, Timer, central::Host, scan_config};
use bt_hci::cmd::le::LeCreateConnCancel;
use core::cell::Cell;
use core::pin::pin;
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, with_timeout};
use fm1::display::graphics::embedded_graphics::{pixelcolor::Rgb565, prelude::RgbColor};
use fm1_bluetooth::hci::Controller;
#[cfg(feature = "encrypted")]
use fm1_bluetooth::hci::{SetupError, SetupReport};
use static_cell::StaticCell;
use trouble_host::prelude::{
    ConnectConfig, Connection, ConnectionEvent, DefaultPacketPool, GattClient, RequestedConnParams,
};

// Check immediately after the host poll that publishes the report.
// A new client attempt would otherwise clear it, even after handoff
// where the original Connection Complete status was success.
#[cfg(feature = "encrypted")]
pub(super) fn aes_fault(report: Option<SetupReport>) -> Option<&'static str> {
    (report.and_then(|r| r.error) == Some(SetupError::Hardware)).then_some("AES FAULT / RESET")
}

#[cfg(all(test, feature = "encrypted"))]
#[test]
fn aes_fault_requires_reset_before_and_after_handoff() {
    for status in [0, 0x16] {
        let mut report = SetupReport {
            status,
            ..SetupReport::default()
        };
        assert_eq!(aes_fault(Some(report)), None);
        report.error = Some(SetupError::Hardware);
        assert_eq!(aes_fault(Some(report)), Some("AES FAULT / RESET"));
    }
}

// Allow room for other primary services when the peer needs enumeration.
const SERVICES: usize = if cfg!(feature = "midi") { 8 } else { 0 };
// In encrypted mode connect also waits for pairing or bond resumption.
const CONNECT_TIMEOUT: Duration =
    Duration::from_secs(if cfg!(feature = "encrypted") { 12 } else { 5 });
pub(super) type Client = GattClient<'static, Controller<'static>, DefaultPacketPool, SERVICES>;

#[cfg(feature = "encrypted")]
#[derive(Clone, Copy, Default)]
pub(super) struct LinkRetries {
    pub misses: u16,
    consecutive: u8,
}

#[cfg(feature = "encrypted")]
impl LinkRetries {
    // A peer termination can also yield HCI 3E. Retry only when our link
    // layer saw no valid packet, before any pairing or bond resumption.
    fn delay(&mut self, report: Option<SetupReport>) -> Option<Duration> {
        if report.and_then(|r| r.error) != Some(SetupError::EstablishmentTimeout) {
            self.consecutive = 0;
            return None;
        }
        self.misses = self.misses.saturating_add(1);
        if self.consecutive >= 2 {
            self.consecutive = 0;
            return None;
        }
        self.consecutive += 1;
        Some(Duration::from_secs(u64::from(self.consecutive)))
    }
}

pub(super) async fn monitor(
    stack: &'static Host,
    reports: &Reports,
    status: &Cell<Status>,
    #[cfg(feature = "encrypted")] setup: &Cell<Option<SetupReport>>,
) -> &'static str {
    // Keep the client and its notification queue out of the foreground
    // stack. Its connection reference must be released before each retry.
    static CLIENT: StaticCell<Option<Client>> = StaticCell::new();
    let slot = CLIENT.init(None);
    loop {
        // Scanning can finish between LCD updates. A command error must
        // never inherit a previous connection's setup report.
        #[cfg(feature = "encrypted")]
        setup.set(None);
        let result = attempt(slot, stack, reports, status).await;
        status.set(result);
        *slot = None;
        #[cfg(feature = "encrypted")]
        {
            let delay = reports.0.borrow_mut().retries.delay(setup.get());
            if let Some(delay) = delay {
                status.set(("3E RETRY", Rgb565::YELLOW));
                Timer::after(delay).await;
                continue;
            }
        }
        // Keep a setup failure on the LCD, with the runner still active.
        // Never put the peer in a rapid loop of rejected pairing requests.
        #[cfg(feature = "encrypted")]
        if result.1 == Rgb565::RED || result.0 == "AUTH NEEDED" {
            reports.0.borrow_mut().disconnect = false;
            while !reports.0.borrow().disconnect {
                Timer::after_millis(50).await;
            }
            continue;
        }
        // Keep polling the same host runner while it handles cancellation
        // or disconnect. Leave the result visible before rediscovery.
        Timer::after_secs(1).await;
    }
}

#[cfg(all(test, feature = "encrypted"))]
#[test]
fn only_local_establishment_timeouts_get_two_automatic_retries() {
    let reports = Reports::default();
    let retry = |report| {
        let delay = reports.0.borrow_mut().retries.delay(report);
        reports.restart();
        delay
    };
    let missed = SetupReport {
        status: 0x3e,
        error: Some(SetupError::EstablishmentTimeout),
        ..SetupReport::default()
    };
    assert_eq!(retry(Some(missed)), Some(Duration::from_secs(1)));
    assert_eq!(retry(Some(missed)), Some(Duration::from_secs(2)));
    assert_eq!(retry(Some(missed)), None);
    assert_eq!(reports.0.borrow().retries.misses, 3);

    // A deliberate retry or a successful connection gets a fresh budget.
    for error in [None, Some(SetupError::Peer(5)), Some(SetupError::Timeout)] {
        assert_eq!(retry(Some(missed)), Some(Duration::from_secs(1)));
        assert_eq!(retry(Some(SetupReport { error, ..missed })), None);
    }
    assert_eq!(retry(None), None);
    assert_eq!(reports.0.borrow().retries.misses, 6);
}

async fn attempt(
    slot: &mut Option<Client>,
    stack: &'static Host,
    reports: &Reports,
    status: &Cell<Status>,
) -> Status {
    let mut central = stack.central();
    reports.restart();
    let Ok(session) = Scanner::new(&mut central).scan(&scan_config(&[])).await else {
        return ("SCAN FAILED", Rgb565::RED);
    };
    status.set(("SCANNING", Rgb565::CYAN));
    let address = loop {
        if let Some(peer) = reports.0.borrow().peer.filter(|p| p.hercules) {
            break peer.address;
        }
        Timer::after_millis(10).await;
    };
    // Wait for LE Set Scan Enable(false) before LE Create Connection.
    // With one peer TrouBLE initiates directly, preserving its address type.
    session.stop().await;
    status.set(("CONNECTING", Rgb565::YELLOW));
    let target = [address];
    let config = ConnectConfig {
        scan_config: scan_config(&target),
        connect_params: RequestedConnParams {
            min_connection_interval: Duration::from_micros(11_250),
            max_connection_interval: Duration::from_micros(11_250),
            supervision_timeout: Duration::from_secs(2),
            ..RequestedConnParams::default()
        },
    };
    // An IRQ can establish the link just as the deadline expires. Keep the
    // future alive while cancelling so it can accept a late success instead
    // of abandoning a connected handle that would block the next scan.
    let mut attempt = pin!(central.connect(&config));
    let connection = match with_timeout(CONNECT_TIMEOUT, attempt.as_mut()).await {
        Ok(Ok(connection)) => connection,
        Ok(Err(_)) => return ("CONNECT FAIL", Rgb565::RED),
        Err(_) => {
            let _ = stack.command(LeCreateConnCancel::new()).await;
            match with_timeout(Duration::from_secs(1), attempt).await {
                Ok(Ok(connection)) => connection,
                _ => return ("CONN TIMEOUT", Rgb565::RED),
            }
        }
    };

    status.set(("MTU WAIT", Rgb565::YELLOW));
    reports.0.borrow_mut().disconnect = false;
    // A peer may request an interval change before completing the MTU
    // exchange. Service connection events throughout the GATT session.
    let result = match select(
        wait_for_stop(stack, &connection, reports),
        connected(slot, stack, &connection, reports, status),
    )
    .await
    {
        Either::First(result) | Either::Second(result) => result,
    };
    if !connection.is_connected() {
        return ("LINK LOST", Rgb565::YELLOW);
    }
    status.set(("DISCONNECTING", Rgb565::YELLOW));
    connection.disconnect();
    match with_timeout(Duration::from_secs(3), until_disconnected(&connection)).await {
        Ok(()) => result,
        Err(_) => ("STOP TIMEOUT", Rgb565::RED),
    }
}

async fn wait_for_stop(
    stack: &'static Host,
    connection: &Connection<'_, DefaultPacketPool>,
    reports: &Reports,
) -> Status {
    // A silent controller must still respond to PLAY. Check for a fresh
    // tap every 50 ms while servicing connection events.
    while connection.is_connected() && !reports.0.borrow().disconnect {
        if let Ok(ConnectionEvent::RequestConnectionParams(request)) =
            with_timeout(Duration::from_millis(50), connection.next()).await
        {
            let _ = request.reject(stack).await;
        }
    }
    ("LOCAL STOP", Rgb565::YELLOW)
}

async fn until_disconnected(connection: &Connection<'_, DefaultPacketPool>) {
    while !matches!(
        connection.next().await,
        ConnectionEvent::Disconnected { .. }
    ) {}
}

async fn connected(
    slot: &mut Option<Client>,
    stack: &'static Host,
    connection: &Connection<'static, DefaultPacketPool>,
    reports: &Reports,
    status: &Cell<Status>,
) -> Status {
    // The peer can initiate its own MTU exchange during key distribution.
    // Give the runner a chance to answer a pending request before
    // Client::new decides whether to start another exchange.
    #[cfg(feature = "encrypted")]
    Timer::after_millis(100).await;

    // Pass only a reference through the timeout. Moving the whole GATT
    // client through this future can exhaust the 8 KiB foreground stack.
    let probe = with_timeout(Duration::from_secs(4), async {
        let client = slot.insert(Client::new(stack, connection).await?);
        reports.0.borrow_mut().mtu = Some(connection.att_mtu());
        while connection.is_connected() && reports.0.borrow().completed == 0 {
            Timer::after_millis(10).await;
        }
        Ok::<_, trouble_host::BleHostError<_>>(client)
    })
    .await;
    let _client = match probe {
        Ok(Ok(client)) => client,
        Ok(Err(_)) => return ("MTU FAILED", Rgb565::RED),
        Err(_) if reports.0.borrow().mtu.is_some() => return ("NO TX CREDIT", Rgb565::RED),
        Err(_) => {
            #[cfg(feature = "encrypted")]
            {
                reports.0.borrow_mut().mtu = Some(connection.att_mtu());
            }
            return ("MTU TIMEOUT", Rgb565::RED);
        }
    };
    #[cfg(feature = "midi")]
    {
        status.set(("DISCOVERING", Rgb565::YELLOW));
        match select(
            _client.task(),
            super::midi::receive(_client, reports, status),
        )
        .await
        {
            Either::First(_) => ("GATT STOPPED", Rgb565::RED),
            Either::Second(result) => result,
        }
    }
    #[cfg(not(feature = "midi"))]
    {
        // TrouBLE also completes the exchange on ATT Error Response.
        // Only a negotiated MTU above the default 23 proves success.
        status.set(if connection.att_mtu() > 23 {
            ("ACL OK", Rgb565::GREEN)
        } else {
            ("MTU DEFAULT", Rgb565::YELLOW)
        });
        core::future::pending().await
    }
}
