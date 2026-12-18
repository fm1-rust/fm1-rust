// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Report what arrived through the MIDI I/O characteristic on this link.

use super::{Reports, Round, Rows, Status, connect::Client};
use core::{cell::Cell, fmt::Write};
use embassy_time::{Duration, with_timeout};
use fm1::display::graphics::embedded_graphics::{pixelcolor::Rgb565, prelude::RgbColor};
use fm1_bluetooth::{
    Received,
    hci::Error as RadioError,
    midi::trouble::{SubscribeError, subscribe},
};
use heapless::String;
use trouble_host::prelude::{AttErrorCode, BleHostError, Error};

#[derive(Default)]
pub(super) struct Input {
    handle: Option<u16>,
    notifications: u32,
    bad_headers: u32,
    events: u32,
    last: Option<Received>,
    att_error: Option<u8>,
}

impl Input {
    fn event(&mut self, event: Received) {
        self.events = self.events.saturating_add(1);
        self.last = Some(event);
    }

    fn failure(&mut self, error: SubscribeError<RadioError>) -> Status {
        let (stage, source) = match error {
            SubscribeError::Service(e) => ("SERVICE FAIL", e),
            SubscribeError::Characteristic(e) => ("MIDI IO FAIL", e),
            SubscribeError::Notifications(e) => ("CCCD FAILED", e),
        };
        if let BleHostError::BleHost(Error::Att(code)) = source {
            self.att_error = Some(code.to_u8());
            if matches!(
                code,
                AttErrorCode::INSUFFICIENT_AUTHENTICATION
                    | AttErrorCode::INSUFFICIENT_ENCRYPTION_KEY_SIZE
                    | AttErrorCode::INSUFFICIENT_ENCRYPTION
            ) {
                return ("AUTH NEEDED", Rgb565::YELLOW);
            }
        }
        (stage, Rgb565::RED)
    }
}

pub(super) async fn receive(client: &Client, reports: &Reports, status: &Cell<Status>) -> Status {
    let mut stream = match with_timeout(Duration::from_secs(5), subscribe(client)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(error)) => return reports.0.borrow_mut().input.failure(error),
        Err(_) => return ("GATT TIMEOUT", Rgb565::RED),
    };
    reports.0.borrow_mut().input.handle = Some(stream.handle());
    status.set(("MIDI READY", Rgb565::GREEN));
    loop {
        // No borrow survives the await. The host may update the completed
        // packet count while the controller is silent.
        let valid = stream
            .next(|event| reports.0.borrow_mut().input.event(event))
            .await;
        let input = &mut reports.0.borrow_mut().input;
        input.notifications = input.notifications.saturating_add(1);
        if !valid {
            input.bad_headers = input.bad_headers.saturating_add(1);
        }
    }
}

fn kind(cin: u8) -> &'static str {
    match cin {
        8 => "NOTE OFF",
        9 => "NOTE ON",
        10 => "POLY AT",
        11 => "CC",
        12 => "PROGRAM",
        13 => "PRESSURE",
        14 => "BEND",
        _ => "SYSTEM",
    }
}

pub(super) fn draw(rows: &mut Rows, round: &Round) {
    let input = &round.input;
    rows.push(84, "DJControl Mix Ultra", Rgb565::WHITE);
    let mut text = String::<48>::new();
    let _ = write!(text, "MTU {:<5}", round.mtu.unwrap_or(23));
    if let Some(code) = input.att_error {
        let _ = write!(text, "ATT ERR {code:02X}");
    } else if let Some(handle) = input.handle {
        let _ = write!(text, "MIDI IO {handle:04X}");
    }
    rows.push(118, &text, Rgb565::WHITE);
    text.clear();
    let _ = write!(
        text,
        "NTF {:<8} BAD {}",
        input.notifications, input.bad_headers
    );
    rows.push(140, &text, Rgb565::WHITE);
    text.clear();
    let _ = write!(text, "EVENTS {}", input.events);
    #[cfg(feature = "encrypted")]
    let _ = write!(text, " MISS {}", round.retries.misses);
    rows.push(162, &text, Rgb565::GREEN);
    text.clear();
    if let Some(event) = input.last {
        let [cin, status, a, b] = event.packet;
        let _ = write!(text, "{:<9} {status:02X} {a:02X} {b:02X}", kind(cin));
    } else if input.handle.is_some() {
        let _ = text.push_str("MOVE A CONTROL");
    }
    rows.push(182, &text, Rgb565::CYAN);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_security_errors_request_pairing() {
        for (code, expected) in [
            (AttErrorCode::INSUFFICIENT_AUTHENTICATION, "AUTH NEEDED"),
            (AttErrorCode::INSUFFICIENT_ENCRYPTION, "AUTH NEEDED"),
            (
                AttErrorCode::INSUFFICIENT_ENCRYPTION_KEY_SIZE,
                "AUTH NEEDED",
            ),
            (AttErrorCode::WRITE_NOT_PERMITTED, "CCCD FAILED"),
        ] {
            let mut input = Input::default();
            let error = SubscribeError::Notifications(Error::Att(code).into());
            assert_eq!(input.failure(error).0, expected);
            assert_eq!(input.att_error, Some(code.to_u8()));
        }
    }

    #[test]
    fn restart_clears_input_and_does_not_reuse_a_subscription() {
        let reports = Reports::default();
        {
            let input = &mut reports.0.borrow_mut().input;
            input.handle = Some(16);
            input.notifications = 1;
            input.event(Received {
                packet: [11, 0xb0, 7, 60],
                timestamp_ms: 1,
                last_timestamp_ms: 1,
            });
            assert_eq!(input.events, 1);
        }
        reports.restart();
        let input = &reports.0.borrow().input;
        assert_eq!(input.handle, None);
        assert_eq!(input.notifications, 0);
        assert_eq!(input.events, 0);
        assert!(input.last.is_none());
    }
}
