// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Typed HCI commands complete in the foreground without a transport.

use super::{Action, Controller, Error, Scan, events};
use crate::stack::{
    connection::valid_timing,
    controller::{ACL_COUNT, ACL_SIZE},
};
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
        if !self.radio.poll(|rx| rx.idle()) {
            return Err(Status::CMD_DISALLOWED.into());
        }
        Ok(())
    }
}

impl ControllerCmdSync<Reset> for Controller<'_> {
    async fn exec(&self, _: &Reset) -> Result<()> {
        self.radio.run(Action::Reset)?;
        self.params.set(None);
        self.random.set(None);
        Ok(())
    }
}

impl ControllerCmdSync<SetEventMask> for Controller<'_> {
    async fn exec(&self, cmd: &SetEventMask) -> Result<()> {
        let mask = cmd.params();
        self.radio.poll(|rx| {
            rx.masks(
                mask.is_le_meta_enabled(),
                mask.is_disconnection_complete_enabled(),
            )
        });
        Ok(())
    }
}

impl ControllerCmdSync<LeSetEventMask> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetEventMask) -> Result<()> {
        let mask = cmd.params();
        self.radio.poll(|rx| {
            rx.le_masks(
                mask.is_le_adv_report_enabled(),
                mask.is_le_conn_complete_enabled(),
                mask.is_le_conn_update_complete_enabled(),
            )
        });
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
        Ok(LeReadBufferSizeReturn {
            le_acl_data_packet_length: ACL_SIZE,
            total_num_le_acl_data_packets: ACL_COUNT,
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

// Both scanning and initiation use 625 us units. The WL82 reserves
// four units between windows and its stop timeout allows 60 units.
fn scan_timing(interval: u16, window: u16) -> Result<()> {
    if !(4..=0x4000).contains(&interval) || !(4..=interval).contains(&window) {
        return Err(Status::INVALID_HCI_PARAMETERS.into());
    }
    if window > 60 || interval.saturating_sub(window) < 4 {
        return Err(Status::UNSUPPORTED.into());
    }
    Ok(())
}

impl ControllerCmdSync<LeSetScanParams> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetScanParams) -> Result<()> {
        self.require_idle()?;
        let p = cmd.params();
        // Copy the packed fields before borrowing the durations.
        let (interval, window) = (p.le_scan_interval, p.le_scan_window);
        let (interval, window) = (interval.as_u16(), window.as_u16());
        let active = p.le_scan_kind == LeScanKind::Active;
        scan_timing(interval, window)?;
        // Passive scans never transmit, so they can also use the host's
        // default address kind.
        if p.scanning_filter_policy != ScanningFilterPolicy::BasicUnfiltered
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
            self.radio.run(Action::Scan(None))?;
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
        self.radio.run(Action::Scan(Some(Scan {
            interval: p.interval,
            window: p.window,
            active: p.active,
            address,
        })))?;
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
    LeAddDeviceToFilterAcceptList,
    LeSetExtScanEnable,
    LeSetAdvEnable,
    LeSetExtAdvEnable<'_>,
    LeSetAdvData,
    LeSetAdvParams,
    LeSetScanResponseData,
);

impl ControllerCmdAsync<LeCreateConn> for Controller<'_> {
    async fn exec(&self, cmd: &LeCreateConn) -> Result<()> {
        self.require_idle()?;
        let p = cmd.params();
        let (interval, window) = (p.le_scan_interval, p.le_scan_window);
        let (interval, window) = (interval.as_u16(), window.as_u16());
        scan_timing(interval, window)?;
        let (min, max, timeout) = (
            p.conn_interval_min,
            p.conn_interval_max,
            p.supervision_timeout,
        );
        let (min, max, timeout) = (min.as_u16(), max.as_u16(), timeout.as_u16());
        let (shortest, longest) = (p.min_ce_length, p.max_ce_length);
        if !(6..=max).contains(&min)
            || !valid_timing(max, p.max_latency, timeout)
            || shortest.as_u16() > longest.as_u16()
        {
            return Err(Status::INVALID_HCI_PARAMETERS.into());
        }
        // One peer by address, no address resolution. Choose the shortest
        // requested interval and attend every event. The CE lengths are
        // informational scheduling hints (Core Vol 4, Part E, 7.8.12).
        if p.use_filter_accept_list
            || p.own_addr_kind != AddrKind::RANDOM
            || !matches!(p.peer_addr_kind, AddrKind::PUBLIC | AddrKind::RANDOM)
            || p.max_latency != 0
        {
            return Err(Status::UNSUPPORTED.into());
        }
        let own = self.random.get().ok_or(Status::INVALID_HCI_PARAMETERS)?;
        let mut peer = [0; 6];
        peer.copy_from_slice(p.peer_addr.raw());
        let params = events::Parameters {
            peer,
            random: p.peer_addr_kind == AddrKind::RANDOM,
            interval: min,
            timeout,
        };
        self.radio.run(Action::Create {
            own,
            interval,
            window,
            params,
        })?;
        Ok(())
    }
}

impl ControllerCmdSync<LeCreateConnCancel> for Controller<'_> {
    async fn exec(&self, _: &LeCreateConnCancel) -> Result<()> {
        self.radio.run(Action::Cancel)?;
        Ok(())
    }
}

impl ControllerCmdSync<Disconnect> for Controller<'_> {
    async fn exec(&self, cmd: &Disconnect) -> Result<()> {
        let p = cmd.params();
        self.radio.run(Action::Disconnect {
            handle: p.handle.into_inner(),
            reason: p.reason as u8,
        })?;
        Ok(())
    }
}

impl ControllerCmdAsync<LeConnUpdate> for Controller<'_> {
    async fn exec(&self, _: &LeConnUpdate) -> Result<()> {
        Err(Status::UNKNOWN_CMD.into())
    }
}
