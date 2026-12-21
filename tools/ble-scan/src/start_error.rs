// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Keep radio startup failures distinguishable on all three LCD diagnostics.

use fm1::power::Error;
use fm1_bluetooth::StartError;

pub const STOP_FAILED: &str = "WL82 BUSY / RESET";

pub fn message(error: StartError) -> &'static str {
    match error {
        StartError::SupplySetup(Error::Busy) => "P33 BUSY",
        StartError::SupplySetup(Error::Timeout) => "P33 TIMEOUT",
        StartError::StopFailed => STOP_FAILED,
        StartError::Calibration => "CALIBRATION FAILED",
        StartError::InterruptInUse => "IRQ IN USE",
        StartError::Address => "ADDRESS ERROR",
        StartError::Cpu1Active => "CPU1 BUSY",
        _ => "RADIO UNAVAILABLE",
    }
}

#[test]
fn supply_errors_are_distinct_from_calibration_failure() {
    assert_eq!(message(StartError::SupplySetup(Error::Busy)), "P33 BUSY");
    assert_eq!(
        message(StartError::SupplySetup(Error::Timeout)),
        "P33 TIMEOUT"
    );
    assert_eq!(message(StartError::Calibration), "CALIBRATION FAILED");
}
