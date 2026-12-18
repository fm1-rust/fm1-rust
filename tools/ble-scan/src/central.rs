// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! One host, one connection, and the same radio settings in both monitors.
use embassy_time::Duration;
use fm1::display::graphics::embedded_graphics::pixelcolor::Rgb565;
use fm1_bluetooth::hci::Controller;
use static_cell::StaticCell;
use trouble_host::prelude::{Address, DefaultPacketPool, HostResources, ScanConfig};

pub(super) type Host = trouble_host::Stack<'static, Controller<'static>, DefaultPacketPool>;
pub(super) type Status = (&'static str, Rgb565);

// Reserve 60 of every 64 legacy scan slots of 625 microseconds.
pub(super) fn scan_config(peers: &[Address]) -> ScanConfig<'_> {
    ScanConfig {
        active: true,
        interval: Duration::from_millis(40),
        window: Duration::from_micros(37_500),
        filter_accept_list: peers,
        ..ScanConfig::default()
    }
}

#[cfg(feature = "encrypted")]
pub(super) fn encrypted(
    controller: Controller<'static>,
) -> Result<Controller<'static>, fm1_bluetooth::hci::Error> {
    // Reply to an early peer MTU request with the same limit as the host.
    // Each packet pool buffer also holds a four-byte L2CAP Basic header.
    const ATT_RX_MTU: u16 = 247;
    const _: () =
        assert!(<DefaultPacketPool as trouble_host::PacketPool>::MTU == ATT_RX_MTU as usize + 4);
    controller.require_encryption_with_att_mtu(ATT_RX_MTU)
}

pub(super) fn build(controller: Controller<'static>) -> &'static Host {
    type Resources = HostResources<DefaultPacketPool, 1, 1, 0, 0>;
    static RESOURCES: StaticCell<Resources> = StaticCell::new();
    static STACK: StaticCell<Host> = StaticCell::new();
    let address = Address::random(controller.address());
    STACK.init_with(|| {
        trouble_host::new(controller, RESOURCES.init_with(Resources::new))
            .set_random_address(address)
            .build()
    })
}
