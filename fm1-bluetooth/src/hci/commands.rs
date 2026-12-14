// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Typed HCI commands complete in the foreground without a transport.

use super::{Controller, Error, Scan};
use bt_hci::{
    cmd::{
        self, Cmd, SyncCmd,
        controller_baseband::{
            HostBufferSize, HostNumberOfCompletedPackets, Reset, SetControllerToHostFlowControl,
            SetEventMask, SetEventMaskPage2,
        },
        info::ReadBdAddr,
        le::{
            LeAddDeviceToFilterAcceptList, LeClearFilterAcceptList, LeConnUpdate, LeCreateConn,
            LeCreateConnCancel, LeReadBufferSize, LeReadBufferSizeReturn,
            LeReadFilterAcceptListSize, LeSetAdvData, LeSetAdvEnable, LeSetAdvParams,
            LeSetEventMask, LeSetExtAdvEnable, LeSetExtScanEnable, LeSetRandomAddr,
            LeSetScanEnable, LeSetScanParams, LeSetScanResponseData,
        },
        link_control::Disconnect,
        status::ReadRssi,
    },
    controller::{ControllerCmdAsync, ControllerCmdSync},
    param::{AddrKind, BdAddr, Error as Status, LeScanKind, ScanningFilterPolicy},
};

type Result<T> = core::result::Result<T, cmd::Error<Error>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Parameters {
    interval: u16,
    window: u16,
    active: bool,
}

impl Controller<'_> {
    fn require_idle(&self) -> Result<()> {
        if self.radio.poll(|rx| rx.scanning()) {
            return Err(Status::CMD_DISALLOWED.into());
        }
        Ok(())
    }
}

impl ControllerCmdSync<Reset> for Controller<'_> {
    async fn exec(&self, _: &Reset) -> Result<()> {
        self.radio.scan(None);
        self.radio.poll(|rx| rx.mask(Some(false), Some(true)));
        self.params.set(None);
        self.random.set(None);
        Ok(())
    }
}

impl ControllerCmdSync<SetEventMask> for Controller<'_> {
    async fn exec(&self, cmd: &SetEventMask) -> Result<()> {
        self.radio
            .poll(|rx| rx.mask(Some(cmd.params().is_le_meta_enabled()), None));
        Ok(())
    }
}

impl ControllerCmdSync<LeSetEventMask> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetEventMask) -> Result<()> {
        self.radio
            .poll(|rx| rx.mask(None, Some(cmd.params().is_le_adv_report_enabled())));
        Ok(())
    }
}

impl ControllerCmdSync<ReadBdAddr> for Controller<'_> {
    async fn exec(&self, _: &ReadBdAddr) -> Result<BdAddr> {
        // The board provides a random static address, no public identity.
        Ok(BdAddr::new([0; 6]))
    }
}

impl ControllerCmdSync<LeSetRandomAddr> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetRandomAddr) -> Result<()> {
        self.require_idle()?;
        let mut address = [0; 6];
        address.copy_from_slice(cmd.params().raw());
        // Core 5.4 Vol 6 Part B, 1.3.2.1. A static address has high bits
        // 11 and the remaining 46 bits must contain both zero and one.
        if address[5] & 0xc0 != 0xc0 {
            return Err(Status::UNSUPPORTED.into());
        }
        if address == [0xff; 6] || address == [0, 0, 0, 0, 0, 0xc0] {
            return Err(Status::INVALID_HCI_PARAMETERS.into());
        }
        self.random.set(Some(address));
        Ok(())
    }
}

impl ControllerCmdSync<LeReadBufferSize> for Controller<'_> {
    async fn exec(&self, _: &LeReadBufferSize) -> Result<LeReadBufferSizeReturn> {
        // A scan-only controller supplies no ACL buffers or credits.
        Ok(LeReadBufferSizeReturn {
            le_acl_data_packet_length: 0,
            total_num_le_acl_data_packets: 0,
        })
    }
}

impl ControllerCmdSync<LeReadFilterAcceptListSize> for Controller<'_> {
    async fn exec(&self, _: &LeReadFilterAcceptListSize) -> Result<u8> {
        Ok(0)
    }
}

impl ControllerCmdSync<LeClearFilterAcceptList> for Controller<'_> {
    async fn exec(&self, _: &LeClearFilterAcceptList) -> Result<()> {
        // The empty list is the only representable list.
        Ok(())
    }
}

impl ControllerCmdSync<LeSetScanParams> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetScanParams) -> Result<()> {
        self.require_idle()?;
        let p = cmd.params();
        // Copy the packed fields before borrowing the durations.
        let (interval, window) = (p.le_scan_interval, p.le_scan_window);
        let (interval, window) = (interval.as_u16(), window.as_u16());
        let active = p.le_scan_kind == LeScanKind::Active;
        // Core 5.4 Vol 4 Part E, 7.8.10. Both clocks count 625 us units.
        if !(4..=0x4000).contains(&interval) || !(4..=interval).contains(&window) {
            return Err(Status::INVALID_HCI_PARAMETERS.into());
        }
        // The WL82 reserves four units between windows and the stop
        // timeout allows a 60-unit window. Reject unsupported timings
        // instead of silently shortening a scan. Passive scans never
        // transmit, so they can also use the host's default address kind.
        if window > 60
            || interval.saturating_sub(window) < 4
            || p.scanning_filter_policy != ScanningFilterPolicy::BasicUnfiltered
            || !(p.own_addr_kind == AddrKind::RANDOM
                || (!active && p.own_addr_kind == AddrKind::PUBLIC))
        {
            return Err(Status::UNSUPPORTED.into());
        }
        self.params.set(Some(Parameters {
            interval,
            window,
            active,
        }));
        Ok(())
    }
}

impl ControllerCmdSync<LeSetScanEnable> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetScanEnable) -> Result<()> {
        if !cmd.params().enable {
            self.radio.scan(None);
            return Ok(());
        }
        self.require_idle()?;
        if cmd.params().filter_duplicates {
            return Err(Status::UNSUPPORTED.into());
        }
        let p = self.params.get().ok_or(Status::CMD_DISALLOWED)?;
        let address = if p.active {
            self.random.get().ok_or(Status::INVALID_HCI_PARAMETERS)?
        } else {
            self.address
        };
        self.radio.scan(Some(Scan {
            interval: p.interval,
            window: p.window,
            active: p.active,
            address,
        }));
        Ok(())
    }
}

// TrouBLE 0.8 requires these command traits even for a legacy scanner.
// Report unsupported commands explicitly. For example, its initialization
// handles an unknown Set Event Mask Page 2 and optional Host Buffer Size.
macro_rules! unsupported {
    ($($ty:ty),* $(,)?) => {$(
        impl ControllerCmdSync<$ty> for Controller<'_> {
            async fn exec(&self, _: &$ty) -> Result<<$ty as SyncCmd>::Return> {
                Err(Status::UNKNOWN_CMD.into())
            }
        }
    )*};
}

unsupported!(
    SetEventMaskPage2,
    HostBufferSize,
    SetControllerToHostFlowControl,
    HostNumberOfCompletedPackets<'_>,
    ReadRssi,
    Disconnect,
    LeAddDeviceToFilterAcceptList,
    LeCreateConnCancel,
    LeSetExtScanEnable,
    LeSetAdvEnable,
    LeSetExtAdvEnable<'_>,
    LeSetAdvData,
    LeSetAdvParams,
    LeSetScanResponseData,
);

impl ControllerCmdAsync<LeCreateConn> for Controller<'_> {
    async fn exec(&self, _: &LeCreateConn) -> Result<()> {
        Err(Status::UNKNOWN_CMD.into())
    }
}

impl ControllerCmdAsync<LeConnUpdate> for Controller<'_> {
    async fn exec(&self, _: &LeConnUpdate) -> Result<()> {
        Err(Status::UNKNOWN_CMD.into())
    }
}
