// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Receive BLE-MIDI with a TrouBLE GATT client (feature `trouble`).
//!
//! Give the client space for the peer's primary services. Run the host
//! runner and [`GattClient::task`] alongside [`subscribe`] and the receive
//! loop. Stop listening when the connection closes and subscribe again
//! on the next link. Handles and partial SysEx messages belong to one link.

use super::{Decoder, MIDI_IO, MIDI_SERVICE, Received};
use core::fmt;
use trouble_host::{
    config::GATT_CLIENT_NOTIFICATION_MTU,
    prelude::{
        AttErrorCode, BleHostError, CharacteristicProp, Controller, Error, GattClient,
        NotificationListener, PacketPool, Uuid,
    },
};

/// The discovery step that failed and the original host or controller error.
#[derive(Debug)]
pub enum SubscribeError<E> {
    /// The server did not expose the MIDI service or discovery failed.
    Service(BleHostError<E>),
    /// The MIDI I/O characteristic or its configuration descriptor was missing or invalid.
    Characteristic(BleHostError<E>),
    /// The client could not listen or the server rejected the configuration write.
    Notifications(BleHostError<E>),
}

/// Discover the MIDI service and enable notifications on its I/O characteristic.
///
/// # Errors
///
/// Returns [`SubscribeError`] if discovery, listener registration, or the
/// configuration write fails. An ATT error is preserved so the caller can
/// decide whether it needs to pair before retrying.
pub async fn subscribe<'a, C: Controller, P: PacketPool, const SERVICES: usize>(
    client: &'a GattClient<'_, C, P, SERVICES>,
) -> Result<Notifications<'a>, SubscribeError<C::Error>> {
    // Some servers do not support Find By Type Value. As in the built-in
    // central, enumerate primary services with Read By Group Type only on
    // that specific error. Preserve authentication failures for the caller.
    let uuid = Uuid::new_long(MIDI_SERVICE);
    let services = match client.services_by_uuid(&uuid).await {
        Err(BleHostError::BleHost(Error::Att(AttErrorCode::REQUEST_NOT_SUPPORTED))) => {
            client.services().await
        }
        result => result,
    }
    .map_err(SubscribeError::Service)?;
    let service = services
        .iter()
        .find(|service| service.uuid() == uuid)
        .ok_or_else(|| SubscribeError::Service(Error::NotFound.into()))?;
    let io = client
        .characteristic_by_uuid::<[u8]>(service, &Uuid::new_long(MIDI_IO))
        .await
        .map_err(SubscribeError::Characteristic)?;
    let cccd = io
        .cccd_handle
        .filter(|_| io.props.any(&[CharacteristicProp::Notify]))
        .ok_or_else(|| SubscribeError::Characteristic(Error::NotSupported.into()))?;

    // The first notification can arrive in the same radio event as the
    // write response. TrouBLE 0.8's subscribe registers its listener after
    // that response. Listen first, then set bit 0 of the little-endian CCCD
    // (Bluetooth Core, Vol 3, Part G, section 3.3.3.3).
    let listener = client.listen(&io).map_err(SubscribeError::Notifications)?;
    client
        .write_handle(cccd, &1_u16.to_le_bytes())
        .await
        .map_err(SubscribeError::Notifications)?;
    Ok(Notifications {
        handle: io.handle,
        listener,
        decoder: Decoder::new(),
    })
}

/// A subscription to the MIDI I/O characteristic on one connection.
pub struct Notifications<'a> {
    handle: u16,
    listener: NotificationListener<'a, GATT_CLIENT_NOTIFICATION_MTU>,
    decoder: Decoder,
}

impl fmt::Debug for Notifications<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Notifications")
            .field("handle", &self.handle)
            .finish_non_exhaustive()
    }
}

impl Notifications<'_> {
    /// Value handle discovered on this link.
    #[must_use]
    pub fn handle(&self) -> u16 {
        self.handle
    }

    /// Wait for one characteristic value and emit its complete MIDI events.
    ///
    /// Returns false for a missing or invalid BLE-MIDI header. A valid
    /// notification can produce zero or several events. Poll the GATT task
    /// concurrently to detect disconnects even when no values arrive.
    pub async fn next(&mut self, emit: impl FnMut(Received)) -> bool {
        let value = self.listener.next().await;
        self.decoder.decode(value.as_ref(), emit)
    }
}
