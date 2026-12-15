// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! Borrowed LE control PDUs (Bluetooth Core, Vol 6, Part B, section 2.4.2).
//!
//! Decode each opcode together with its exact wire layout. A malformed PDU
//! gets LL_UNKNOWN_RSP before either role can act on it. Keep valid but
//! unsupported PDUs distinct because encryption can defer their response.

use super::*;

#[derive(Clone, Copy)]
pub(in crate::stack) enum Control<'a> {
    Update(&'a [u8; 11]),
    ChannelMap {
        channels: [u8; 5],
        instant: u16,
    },
    Terminate(u8),
    EncryptionRequest {
        rand: &'a [u8; 8],
        ediv: u16,
        contribution: &'a [u8; 12],
    },
    EncryptionResponse(&'a [u8; 12]),
    StartEncryptionRequest,
    StartEncryptionResponse,
    PauseEncryptionResponse,
    Unknown(u8),
    Reject(u8),
    ExtendedReject {
        rejected: u8,
        reason: u8,
    },
    FeatureRequest(u8),
    PeripheralFeatureRequest(u8),
    FeatureResponse(u8),
    Version,
    Parameters(&'a [u8; 23]),
    ParameterResponse,
    Ping,
    Length {
        max_tx: u8,
    },
    PhyRequest,
    PhyUpdate(u8),
    Unsupported,
}

impl<'a> Control<'a> {
    pub(super) fn decode(op: u8, data: &'a [u8]) -> Option<Self> {
        Some(match (op, data) {
            (LL_CONNECTION_UPDATE_IND, _) => Self::Update(data.try_into().ok()?),
            (LL_CHANNEL_MAP_IND, &[a, b, c, d, e, lo, hi]) => Self::ChannelMap {
                channels: [a, b, c, d, e & 0x1f],
                instant: u16::from_le_bytes([lo, hi]),
            },
            (LL_TERMINATE_IND, &[reason]) => Self::Terminate(reason),
            (LL_ENC_REQ, _) => {
                let (rand, rest) = data.split_first_chunk::<8>()?;
                let (ediv, contribution) = rest.split_first_chunk::<2>()?;
                Self::EncryptionRequest {
                    rand,
                    ediv: u16::from_le_bytes(*ediv),
                    contribution: contribution.try_into().ok()?,
                }
            }
            (LL_ENC_RSP, _) => Self::EncryptionResponse(data.try_into().ok()?),
            (LL_START_ENC_REQ, []) => Self::StartEncryptionRequest,
            (LL_START_ENC_RSP, []) => Self::StartEncryptionResponse,
            (LL_PAUSE_ENC_RSP, []) => Self::PauseEncryptionResponse,
            (LL_UNKNOWN_RSP, &[op]) => Self::Unknown(op),
            (LL_REJECT_IND, &[reason]) => Self::Reject(reason),
            (LL_REJECT_EXT_IND, &[rejected, reason]) => Self::ExtendedReject { rejected, reason },
            // Only the first octet contains features we implement.
            (LL_FEATURE_REQ, &[peer, ..]) if data.len() == 8 => Self::FeatureRequest(peer),
            (LL_PERIPHERAL_FEATURE_REQ, &[peer, ..]) if data.len() == 8 => {
                Self::PeripheralFeatureRequest(peer)
            }
            (LL_FEATURE_RSP, &[peer, ..]) if data.len() == 8 => Self::FeatureResponse(peer),
            (LL_VERSION_IND, [_, _, _, _, _]) => Self::Version,
            (LL_CONNECTION_PARAM_REQ, _) => Self::Parameters(data.try_into().ok()?),
            (LL_CONNECTION_PARAM_RSP, _) if data.len() == 23 => Self::ParameterResponse,
            (LL_PING_REQ, []) => Self::Ping,
            // The peer's maximum receive octets and time bound our transmissions.
            (LL_LENGTH_REQ | LL_LENGTH_RSP, &[a, b, c, d, _, _, _, _]) => Self::Length {
                max_tx: length_limit(u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])),
            },
            (LL_PHY_REQ, [_, _]) => Self::PhyRequest,
            (LL_PHY_UPDATE_IND, &[tx, rx, _, _]) => Self::PhyUpdate(tx | rx),
            (LL_PAUSE_ENC_REQ | LL_PING_RSP, [])
            | (LL_PHY_RSP | LL_MIN_USED_CHANNELS_IND, [_, _]) => Self::Unsupported,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_opcode_accepts_only_its_exact_wire_length() {
        // Whole PDU sizes from the original link layer, including the opcode.
        let sizes = [
            12, 8, 2, 23, 13, 1, 1, 2, 9, 9, 1, 1, 6, 2, 9, 24, 24, 3, 1, 1, 9, 9, 3, 3, 5, 3,
        ];
        let buf = [0; 250];
        for op in 0..=u8::MAX {
            for len in 0..=buf.len() {
                let expected = sizes.get(usize::from(op)) == Some(&(len + 1));
                assert_eq!(
                    Control::decode(op, &buf[..len]).is_some(),
                    expected,
                    "opcode {op}, payload {len}"
                );
            }
        }
    }
}
