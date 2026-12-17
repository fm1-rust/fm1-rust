// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! A single-connection BLE-MIDI peripheral using TrouBLE's GATT server.
//!
//! Advertise [`ADV_DATA`] and put the local name in the scan response.
//! Give the connection the table from [`server`]. Use [`super::Decoder`]
//! on writes to the MIDI I/O handle. Send [`super::Encoder`] packets with
//! `notify_raw` once the client enables notifications. The host handles
//! discovery, the client configuration descriptor, and ATT responses.

use super::{MIDI_IO, MIDI_SERVICE};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use trouble_host::prelude::{
    AttributeServer, AttributeTable, Characteristic, CharacteristicProp,
    GAP_SERVICE_ATTRIBUTE_COUNT, GapConfig, PacketPool, Service, Uuid,
};

/// General discoverability, LE only, and a complete list of 128-bit services.
pub const ADV_DATA: [u8; 21] = {
    let mut data = [0; 21];
    let (flags, service) = data.split_at_mut(5);
    flags.copy_from_slice(&[2, 1, 6, 17, 7]);
    service.copy_from_slice(&MIDI_SERVICE);
    data
};

/// A 247-byte ATT MTU leaves 244 bytes after the opcode and handle.
/// At smaller MTUs, limit notifications to the negotiated MTU minus three.
pub const MAX_VALUE: usize = 244;

// Primary service, characteristic declaration, value, and notification CCCD.
const ATTRIBUTES: usize = GAP_SERVICE_ATTRIBUTE_COUNT + 4;

/// One MIDI instrument with the standard GAP and GATT services.
pub type Server<'a, P> = AttributeServer<'a, CriticalSectionRawMutex, P, ATTRIBUTES, 1>;

/// Variable-length MIDI I/O value shared by writes and notifications.
pub type MidiIo = Characteristic<heapless::Vec<u8, MAX_VALUE>>;

/// Create a server borrowing the device name and characteristic storage.
///
/// This profile accepts unencrypted MIDI traffic. Build a fresh table for
/// each connection so a newly connected client cannot read previous writes.
///
/// # Errors
/// Returns an error if the GAP device name exceeds 22 bytes.
pub fn server<'a, P: PacketPool>(
    name: &'a str,
    storage: &'a mut [u8; MAX_VALUE],
) -> Result<(Server<'a, P>, MidiIo), &'static str> {
    let mut table = AttributeTable::new();
    GapConfig::default(name).build(&mut table)?;
    let io = table
        .add_service(Service::new(Uuid::new_long(MIDI_SERVICE)))
        .add_characteristic(
            Uuid::new_long(MIDI_IO),
            [
                CharacteristicProp::Read,
                CharacteristicProp::WriteWithoutResponse,
                CharacteristicProp::Write,
                CharacteristicProp::Notify,
            ],
            heapless::Vec::new(),
            storage,
        )
        .build();
    Ok((AttributeServer::new(table), io))
}
