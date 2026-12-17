// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Connectable legacy advertising (Core Vol 4, Part E, 7.8.5 and 7.8.7-9).

use super::{Action, Controller, commands::Result};
use bt_hci::{
    cmd::{
        Cmd,
        le::{LeSetAdvData, LeSetAdvEnable, LeSetAdvParams, LeSetScanResponseData},
    },
    controller::ControllerCmdSync,
    param::{AddrKind, AdvChannelMap, AdvFilterPolicy, AdvKind, Error as Status},
};

// Keep the host's data across disable and re-enable. The random address
// can change in between, so the link layer builds both PDUs at enable.
pub(super) struct Advertising {
    pub(super) interval: Option<u16>,
    pub(super) data: Payload,
    pub(super) response: Payload,
}

impl Advertising {
    pub(super) const fn new() -> Self {
        Self {
            interval: None,
            data: Payload::EMPTY,
            response: Payload::EMPTY,
        }
    }
}

pub(super) struct Payload {
    len: u8,
    bytes: [u8; 31],
}

impl Payload {
    const EMPTY: Self = Self {
        len: 0,
        bytes: [0; 31],
    };

    fn new(len: u8, bytes: [u8; 31]) -> Result<Self> {
        if usize::from(len) > bytes.len() {
            return Err(Status::INVALID_HCI_PARAMETERS.into());
        }
        Ok(Self { len, bytes })
    }

    pub(super) fn as_slice(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len)]
    }
}

impl ControllerCmdSync<LeSetAdvParams> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetAdvParams) -> Result<()> {
        self.require_idle()?;
        let p = cmd.params();
        let (min, max) = (p.adv_interval_min, p.adv_interval_max);
        let (min, max) = (min.as_u16(), max.as_u16());
        // The HCI and radio interval units are both 625 us. Choose the
        // shortest requested interval between 20 ms and 10.24 s.
        if !(0x20..=max).contains(&min) || max > 0x4000 || p.adv_channel_map == AdvChannelMap::new()
        {
            return Err(Status::INVALID_HCI_PARAMETERS.into());
        }
        if p.adv_kind != AdvKind::AdvInd
            || p.own_addr_kind != AddrKind::RANDOM
            || p.adv_filter_policy != AdvFilterPolicy::Unfiltered
            || p.adv_channel_map != AdvChannelMap::ALL
        {
            return Err(Status::UNSUPPORTED.into());
        }
        self.radio
            .poll(|state| state.advertising.interval = Some(min));
        Ok(())
    }
}

impl ControllerCmdSync<LeSetAdvData> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetAdvData) -> Result<()> {
        self.require_idle()?;
        let data = Payload::new(cmd.params().data_len, cmd.params().data)?;
        self.radio.poll(|state| state.advertising.data = data);
        Ok(())
    }
}

impl ControllerCmdSync<LeSetScanResponseData> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetScanResponseData) -> Result<()> {
        self.require_idle()?;
        let data = Payload::new(cmd.params().data_len, cmd.params().data)?;
        self.radio.poll(|state| state.advertising.response = data);
        Ok(())
    }
}

impl ControllerCmdSync<LeSetAdvEnable> for Controller<'_> {
    async fn exec(&self, cmd: &LeSetAdvEnable) -> Result<()> {
        let address = if *cmd.params() {
            Some(self.random.get().ok_or(Status::INVALID_HCI_PARAMETERS)?)
        } else {
            None
        };
        self.radio.run(Action::Advertise(address))?;
        Ok(())
    }
}
