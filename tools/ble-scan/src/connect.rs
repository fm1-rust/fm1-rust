// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connect through TrouBLE and check both directions of the HCI ACL path.

use super::{Controller, DefaultPacketPool, Reports, Scanner, Status, Timer, scan_config};
use bt_hci::cmd::le::LeCreateConnCancel;
use core::cell::Cell;
use core::pin::pin;
use embassy_time::{Duration, with_timeout};
use fm1::display::graphics::embedded_graphics::{pixelcolor::Rgb565, prelude::RgbColor};
use trouble_host::prelude::{
    ConnectConfig, Connection, ConnectionEvent, GattClient, RequestedConnParams, Stack,
};

type Host<'a> = Stack<'a, Controller<'static>, DefaultPacketPool>;

pub(super) async fn monitor(
    stack: &Host<'_>,
    reports: &Reports,
    status: &Cell<Status>,
) -> &'static str {
    loop {
        status.set(attempt(stack, reports, status).await);
        // Keep polling the same host runner while it handles cancellation
        // or disconnect. Leave the result visible before rediscovery.
        Timer::after_secs(1).await;
    }
}

async fn attempt(stack: &Host<'_>, reports: &Reports, status: &Cell<Status>) -> Status {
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
    let probe = with_timeout(Duration::from_secs(4), async {
        // GattClient::new runs the ATT exchange before any service discovery.
        // Wait separately for the controller to return a transmit credit.
        GattClient::<_, _, 0>::new(stack, &connection).await?;
        reports.0.borrow_mut().mtu = Some(connection.att_mtu());
        while connection.is_connected() && reports.0.borrow().completed == 0 {
            Timer::after_millis(10).await;
        }
        Ok::<_, trouble_host::BleHostError<_>>(())
    })
    .await;
    if !connection.is_connected() {
        return ("LINK LOST", Rgb565::YELLOW);
    }
    let result = match probe {
        Ok(Ok(())) => {
            // TrouBLE also completes the exchange on ATT Error Response.
            // Only a negotiated MTU above the default 23 proves success.
            status.set(if connection.att_mtu() > 23 {
                ("ACL OK", Rgb565::GREEN)
            } else {
                ("MTU DEFAULT", Rgb565::YELLOW)
            });
            // A tap during discovery must not close a newly established
            // connection. Check for a fresh tap at least every 50 ms.
            reports.0.borrow_mut().disconnect = false;
            while connection.is_connected() && !reports.0.borrow().disconnect {
                if let Ok(ConnectionEvent::RequestConnectionParams(request)) =
                    with_timeout(Duration::from_millis(50), connection.next()).await
                {
                    // Keep this probe at the initial connection parameters.
                    let _ = request.reject(stack).await;
                }
            }
            if !connection.is_connected() {
                return ("LINK LOST", Rgb565::YELLOW);
            }
            ("LOCAL STOP", Rgb565::YELLOW)
        }
        Ok(Err(_)) => ("MTU FAILED", Rgb565::RED),
        Err(_) if reports.0.borrow().mtu.is_some() => ("NO TX CREDIT", Rgb565::RED),
        Err(_) => ("MTU TIMEOUT", Rgb565::RED),
    };
    status.set(("DISCONNECTING", Rgb565::YELLOW));
    connection.disconnect();
    match with_timeout(Duration::from_secs(3), until_disconnected(&connection)).await {
        Ok(()) => result,
        Err(_) => ("STOP TIMEOUT", Rgb565::RED),
    }
}

async fn until_disconnected(connection: &Connection<'_, DefaultPacketPool>) {
    while !matches!(
        connection.next().await,
        ConnectionEvent::Disconnected { .. }
    ) {}
}
