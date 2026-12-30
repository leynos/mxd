//! Handshake metadata captured from the Hotline preamble.
//!
//! The Wireframe runtime hands the accepted preamble to connection setup
//! through `ConnectionView`, so connection-scoped state no longer needs
//! task-local or registry-based hand-off. This module keeps the metadata type
//! shared by the compatibility policies and test fixtures.

#![expect(clippy::big_endian_bytes, reason = "network protocol uses big-endian")]

use crate::protocol::{Handshake, VERSION};

/// Handshake parameters captured from the Hotline preamble.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandshakeMetadata {
    /// Application-specific sub-protocol identifier.
    pub sub_protocol: u32,
    /// Protocol version negotiated during the handshake.
    pub version: u16,
    /// Application-defined sub-version negotiated during the handshake.
    pub sub_version: u16,
}

impl Default for HandshakeMetadata {
    fn default() -> Self {
        Self {
            sub_protocol: 0,
            version: VERSION,
            sub_version: 0,
        }
    }
}

impl HandshakeMetadata {
    /// Return the four-byte sub-protocol tag in network byte order.
    #[must_use]
    pub const fn sub_protocol_tag(&self) -> [u8; 4] { self.sub_protocol.to_be_bytes() }
}

impl From<Handshake> for HandshakeMetadata {
    fn from(value: Handshake) -> Self {
        Self {
            sub_protocol: value.sub_protocol,
            version: value.version,
            sub_version: value.sub_version,
        }
    }
}

impl From<&Handshake> for HandshakeMetadata {
    fn from(value: &Handshake) -> Self {
        Self {
            sub_protocol: value.sub_protocol,
            version: value.version,
            sub_version: value.sub_version,
        }
    }
}

#[cfg(test)]
mod tests {
    //! Tests for handshake metadata conversion and tag formatting.

    use rstest::rstest;

    use super::*;

    #[rstest]
    fn default_metadata_uses_protocol_version() {
        let metadata = HandshakeMetadata::default();

        assert_eq!(
            metadata.sub_protocol, 0,
            "default metadata must use an empty sub-protocol"
        );
        assert_eq!(
            metadata.version, VERSION,
            "default metadata must use the protocol version"
        );
        assert_eq!(
            metadata.sub_version, 0,
            "default metadata must use no sub-version"
        );
    }

    #[rstest]
    fn converts_handshake_by_value_and_reference() {
        let handshake = Handshake {
            sub_protocol: u32::from_be_bytes(*b"CHAT"),
            version: VERSION,
            sub_version: 4,
        };

        let from_ref = HandshakeMetadata::from(&handshake);
        let from_value = HandshakeMetadata::from(handshake);

        assert_eq!(
            from_ref, from_value,
            "by-value and by-reference conversion must agree"
        );
        assert_eq!(
            from_ref.sub_protocol_tag(),
            *b"CHAT",
            "sub-protocol tag must preserve network byte order"
        );
        assert_eq!(
            from_ref.version, VERSION,
            "converted metadata must preserve the protocol version"
        );
        assert_eq!(
            from_ref.sub_version, 4,
            "converted metadata must preserve the sub-version"
        );
    }
}
