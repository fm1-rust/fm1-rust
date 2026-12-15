// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connect through TrouBLE and check both directions of the HCI ACL path.

use super::{Controller, DefaultPacketPool, Host, Reports, Scanner, Status, Timer, scan_config};
use bt_hci::cmd::le::LeCreateConnCancel;
use core::cell::Cell;
use core::pin::pin;
use embassy_time::{Duration, with_timeout};
use fm1::display::graphics::embedded_graphics::{pixelcolor::Rgb565, prelude::RgbColor};
use static_cell::StaticCell;
use trouble_host::prelude::{
    ConnectConfig, Connection, ConnectionEvent, GattClient, RequestedConnParams,
};

// Allow room for other primary services when the peer needs enumeration.
const SERVICES: usize = if cfg!(feature = "midi") { 8 } else { 0 };
pub(super) type Client = GattClient<'static, Controller<'static>, DefaultPacketPool, SERVICES>;

pub(super) async fn monitor(
    stack: &'static Host,
    reports: &Reports,
    status: &Cell<Status>,
) -> &'static str {
    // Keep the client and its notification queue out of the foreground
    // stack. Its connection reference must be released before each retry.
    static CLIENT: StaticCell<Option<Client>> = StaticCell::new();
    let slot = CLIENT.init(None);
    loop {
        status.set(attempt(slot, stack, reports, status).await);
        *slot = None;
        // Keep polling the same host runner while it handles cancellation
        // or disconnect. Leave the result visible before rediscovery.
        Timer::after_secs(1).await;
    }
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
    let connection = match with_timeout(Duration::from_secs(5), attempt.as_mut()).await {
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
    let result = connected(slot, stack, &connection, reports, status).await;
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
        Err(_) => return ("MTU TIMEOUT", Rgb565::RED),
    };
    reports.0.borrow_mut().disconnect = false;
    let stop = wait_for_stop(stack, connection, reports);
    #[cfg(feature = "midi")]
    {
        use embassy_futures::select::{Either3, select3};
        status.set(("DISCOVERING", Rgb565::YELLOW));
        match select3(
            _client.task(),
            stop,
            super::midi::receive(_client, reports, status),
        )
        .await
        {
            Either3::First(_) => ("GATT STOPPED", Rgb565::RED),
            Either3::Second(result) | Either3::Third(result) => result,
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
        stop.await
    }
}
