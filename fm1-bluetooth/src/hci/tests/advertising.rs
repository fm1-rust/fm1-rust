// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0

use super::*;
use bt_hci::{
    cmd::le::{LeSetAdvData, LeSetAdvEnable, LeSetAdvParams, LeSetScanResponseData},
    param::{AdvChannelMap, AdvFilterPolicy, AdvKind},
};

// Public InitA, random AdvA, 15 ms interval, latency of two events,
// 2 s timeout, sleep clock accuracy class 3, and hop increment 7.
const CONNECT: [u8; 36] = [
    0x85, 34, 6, 5, 4, 3, 2, 1, 1, 2, 3, 4, 5, 0xc6, 0x6b, 0x4a, 0x65, 0x50, 0x56, 0x34, 0x12, 2,
    0, 0, 12, 0, 2, 0, 200, 0, 255, 255, 255, 255, 31, 0x67,
];

fn advertising(min: u16, max: u16, channels: AdvChannelMap) -> LeSetAdvParams {
    LeSetAdvParams::new(
        Duration::from_u16(min),
        Duration::from_u16(max),
        AdvKind::AdvInd,
        AddrKind::RANDOM,
        AddrKind::PUBLIC,
        BdAddr::new([0; 6]),
        channels,
        AdvFilterPolicy::Unfiltered,
    )
}

fn configured(radio: &SimulatedRadio) -> Controller<'_> {
    let c = Controller::simulated(radio).expect("idle radio");
    ready(LeSetRandomAddr::new(BdAddr::new(c.address())).exec(&c)).expect("random address");
    ready(SetEventMask::new(EventMask::new().enable_le_meta(true)).exec(&c)).expect("LE events");
    ready(advertising(160, 320, AdvChannelMap::ALL).exec(&c)).expect("configure advertising");
    c
}

#[test]
fn invalid_commands_preserve_the_last_valid_advertisement() {
    let radio = SimulatedRadio::new();
    let c = configured(&radio);
    for (min, max) in [(31, 32), (33, 32), (32, 0x4001)] {
        assert!(matches!(
            ready(advertising(min, max, AdvChannelMap::ALL).exec(&c)),
            Err(cmd::Error::Hci(Status::INVALID_HCI_PARAMETERS))
        ));
    }
    assert!(matches!(
        ready(advertising(32, 32, AdvChannelMap::CHANNEL_37).exec(&c)),
        Err(cmd::Error::Hci(Status::UNSUPPORTED))
    ));
    ready(LeSetAdvData::new(31, [0xaa; 31]).exec(&c)).expect("full payload");
    assert!(matches!(
        ready(LeSetAdvData::new(32, [0xbb; 31]).exec(&c)),
        Err(cmd::Error::Hci(Status::INVALID_HCI_PARAMETERS))
    ));
    assert!(matches!(
        ready(LeSetScanResponseData::new(255, [0xcc; 31]).exec(&c)),
        Err(cmd::Error::Hci(Status::INVALID_HCI_PARAMETERS))
    ));
    ready(LeSetAdvEnable::new(true).exec(&c)).expect("start");
    assert_eq!(
        &radio.advertising_data().expect("advertising")[8..],
        &[0xaa; 31]
    );
    assert_eq!(
        radio.scan_response_data().expect("empty scan response")[1],
        6
    );
    assert!(matches!(
        ready(params(LeScanKind::Active, 64, 60).exec(&c)),
        Err(cmd::Error::Hci(Status::CMD_DISALLOWED))
    ));
    ready(Reset::new().exec(&c)).expect("reset");
    assert!(!radio.advertising());
    assert!(!radio.accept_connection(&CONNECT));
    assert!(ready(LeSetAdvEnable::new(true).exec(&c)).is_err());
}

#[test]
fn missed_first_event_resumes_advertising_unless_disabled() {
    let radio = SimulatedRadio::new();
    let c = configured(&radio);
    ready(LeSetAdvEnable::new(true).exec(&c)).expect("start");
    let adv = radio.advertising_data().expect("advertising");
    let mut elsewhere = CONNECT;
    elsewhere[8] ^= 1;
    assert!(!radio.accept_connection(&elsewhere));
    assert!(radio.accept_connection(&CONNECT));
    assert!(!radio.advertising());
    assert!(matches!(
        ready(LeCreateConnCancel::new().exec(&c)),
        Err(cmd::Error::Hci(Status::CMD_DISALLOWED))
    ));
    radio.event_end(7, false, 120_000);
    assert_eq!(radio.advertising_data(), Some(adv));
    empty(&c);
    assert!(radio.accept_connection(&CONNECT));
    ready(LeSetAdvEnable::new(false).exec(&c)).expect("cancel advertising");
    radio.event_end(7, false, 120_000);
    assert!(!radio.advertising());
    empty(&c);
}

#[test]
fn late_disable_preserves_the_handle_and_negotiated_latency() {
    let radio = SimulatedRadio::new();
    let c = configured(&radio);
    ready(LeSetAdvEnable::new(true).exec(&c)).expect("start");
    assert!(radio.accept_connection(&CONNECT));
    empty(&c);
    radio.receive(&[1, 0]);
    ready(LeSetAdvEnable::new(false).exec(&c)).expect("late disable");
    next(&c, |data| {
        assert_eq!(
            data,
            &[1, 0, 1, 0, 1, 0, 6, 5, 4, 3, 2, 1, 12, 0, 2, 0, 200, 0, 3]
        );
    });
    // LL_CONNECTION_UPDATE_IND changes only the latency at instant 6.
    radio.receive(&[3, 12, 0, 2, 0, 0, 12, 0, 1, 0, 200, 0, 6, 0]);
    radio.event_end(5, true, 90_000);
    empty(&c);
    radio.event_end(6, true, 15_000);
    next(&c, |data| {
        assert_eq!(data, &[3, 0, 1, 0, 12, 0, 1, 0, 200, 0])
    });
}

#[cfg(feature = "hci-pairing")]
#[test]
fn central_pairing_policy_cannot_open_an_unencrypted_peripheral_link() {
    let radio = SimulatedRadio::new();
    let c = configured(&radio).require_encryption().expect("idle");
    assert!(matches!(
        ready(LeSetAdvEnable::new(true).exec(&c)),
        Err(cmd::Error::Hci(Status::UNSUPPORTED))
    ));
    assert!(!radio.advertising());
}
