// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Show the first setup failure or the ACL exchange preceding an MTU timeout.

use super::{Rgb565, RgbColor, Round, Rows, String, Write};
use fm1_bluetooth::{
    PairingStage,
    hci::{SetupError, SetupReport},
};

pub(super) fn draw(rows: &mut Rows, report: SetupReport, status: &str, round: &Round) {
    let fault = report.error == Some(SetupError::Hardware);
    if report.status == 0 && !fault {
        mtu(rows, report, status, round);
        return;
    }
    rows.push(62, status, Rgb565::RED);
    let phase = match report.stage {
        Some(PairingStage::Features) => "FEATURES",
        Some(PairingStage::Response) => "PAIR RESPONSE",
        Some(PairingStage::Confirm) => "CONFIRM",
        Some(PairingStage::Random) => "RANDOM",
        Some(PairingStage::Encryption) => "ENCRYPTION",
        Some(PairingStage::Keys) => "KEYS",
        Some(PairingStage::Resume) => "RESUME",
        None => "LINK SETUP",
    };
    let mut text = String::<32>::new();
    let _ = write!(text, "AT {phase}");
    rows.push(84, &text, Rgb565::YELLOW);
    text.clear();
    let (why, code) = match report.error {
        Some(SetupError::Peer(n)) => ("PEER SMP", Some(n)),
        Some(SetupError::Local(n)) => ("LOCAL SMP", Some(n)),
        Some(SetupError::Encryption(n)) => ("LL ENC", Some(n)),
        Some(SetupError::Unexpected(n)) => ("UNEXPECTED SMP", Some(n)),
        Some(SetupError::EstablishmentTimeout) => ("NO FIRST PACKET", None),
        Some(SetupError::Timeout) => ("TIMEOUT", None),
        Some(SetupError::Unsupported) => ("NO LE ENCRYPTION", None),
        Some(SetupError::Policy) => ("PAIR POLICY", None),
        Some(SetupError::State) => ("ENC STATE", None),
        Some(SetupError::Hardware) => ("AES FAULT / RESET", None),
        Some(SetupError::Queue) => ("TX QUEUE", None),
        None => ("LINK ENDED", None),
    };
    let _ = text.push_str(why);
    if let Some(n) = code {
        let _ = write!(text, " {n:02X}");
    }
    rows.push(118, &text, Rgb565::RED);
    text.clear();
    response(&mut text, report);
    rows.push(140, &text, Rgb565::WHITE);
    text.clear();
    if let Some(flags) = report.security_request {
        let _ = write!(text, "SEC {flags:02X}");
    } else {
        let _ = text.push_str("SEC --");
    }
    let _ = write!(text, "     HCI {:02X}", report.status);
    rows.push(162, &text, Rgb565::WHITE);
    if !fault {
        rows.push(182, "TAP PLAY TO RETRY", Rgb565::CYAN);
    }
}

fn response(text: &mut String<32>, report: SetupReport) {
    if let Some(fields) = report.response {
        let _ = text.push_str("RSP");
        for byte in fields {
            let _ = write!(text, " {byte:02X}");
        }
    } else {
        let _ = text.push_str("RSP NONE");
    }
}

fn opcode(text: &mut String<32>, label: &str, code: Option<u8>) {
    let _ = text.push_str(label);
    match code {
        Some(op) => {
            let _ = write!(text, "{op:02X}");
        }
        None => {
            let _ = text.push_str("--");
        }
    }
}

fn mtu(rows: &mut Rows, report: SetupReport, status: &str, round: &Round) {
    let mut text = String::<32>::new();
    let _ = write!(text, "{status:<13} ROUND {}", round.number);
    rows.push(62, &text, Rgb565::RED);
    text.clear();
    opcode(&mut text, "TX ", report.tx_att);
    let _ = write!(text, " ACK {}", u8::from(report.acknowledged));
    opcode(&mut text, " RX ", report.rx_att);
    rows.push(84, &text, Rgb565::YELLOW);
    text.clear();
    opcode(&mut text, "PRE ATT ", report.early_att);
    if report.answered_mtu.is_some() {
        let _ = text.push('+');
    }
    opcode(&mut text, " SIG ", report.early_signal);
    if report.rejected_update {
        let _ = text.push('+');
    }
    if report.deferred_mtu {
        let _ = text.push_str(" HELD");
    }
    rows.push(118, &text, Rgb565::WHITE);
    text.clear();
    opcode(&mut text, "POST SIG ", report.rx_signal);
    opcode(&mut text, " SMP ", report.rx_smp);
    rows.push(140, &text, Rgb565::WHITE);
    text.clear();
    response(&mut text, report);
    rows.push(162, &text, Rgb565::WHITE);
    text.clear();
    let _ = write!(text, "MTU {} ", round.mtu.unwrap_or(23));
    if let Some(peer) = report.answered_mtu {
        let _ = write!(text, "PEER {peer} DONE {}", round.completed);
    } else {
        let _ = write!(text, "TX DONE {}", round.completed);
    }
    rows.push(182, &text, Rgb565::CYAN);
}

#[test]
fn timeout_shows_the_ack_separately_from_the_att_reply() {
    let mut rows = Rows::default();
    let report = SetupReport {
        tx_att: Some(2),
        acknowledged: true,
        early_att: Some(2),
        early_signal: Some(0x12),
        deferred_mtu: true,
        response: Some([3, 0, 1, 16, 0, 1]),
        ..SetupReport::default()
    };
    let mut round = Round::default();
    round.number = 2;
    round.mtu = Some(23);
    round.completed = 1;
    draw(&mut rows, report, "MTU TIMEOUT", &round);
    let mut lines = rows.0.iter().map(|(_, line, _)| line.as_str());
    assert_eq!(lines.next(), Some("MTU TIMEOUT   ROUND 2"));
    assert_eq!(lines.next(), Some("TX 02 ACK 1 RX --"));
    assert_eq!(lines.next(), Some("PRE ATT 02 SIG 12 HELD"));
    assert_eq!(lines.next(), Some("POST SIG -- SMP --"));
    assert_eq!(lines.next(), Some("RSP 03 00 01 10 00 01"));
    assert_eq!(lines.next(), Some("MTU 23 TX DONE 1"));
}

#[test]
fn early_replies_are_visible_even_if_the_host_request_times_out() {
    let mut rows = Rows::default();
    let report = SetupReport {
        early_att: Some(2),
        early_signal: Some(0x12),
        answered_mtu: Some(185),
        rejected_update: true,
        ..SetupReport::default()
    };
    draw(&mut rows, report, "MTU TIMEOUT", &Round::default());
    let mut lines = rows.0.iter().map(|(_, line, _)| line.as_str());
    assert_eq!(lines.nth(2), Some("PRE ATT 02+ SIG 12+"));
    assert_eq!(lines.next_back(), Some("MTU 23 PEER 185 DONE 0"));
}
