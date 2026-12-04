//! Revocation at the link handshake (#1730, FR-009, research R7): after TLS and before `Welcome`,
//! the orchestrator asks a [`RevocationSource`] about the certificate's daemon id and serial. This
//! module defines the interface and the empty default; #1729's store supplies the real one.

use crate::protocol::routing::WireDaemonId;

/// Whether a daemon certificate was revoked.
pub trait RevocationSource: Send + Sync {
    /// Whether the certificate of `daemon` with `serial` (lower-case hex, no leading zeros) is
    /// revoked.
    fn is_revoked(&self, daemon: &WireDaemonId, serial: &str) -> bool;
}

/// Revokes nothing: the default until a store is wired in.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRevocations;

impl RevocationSource for NoRevocations {
    fn is_revoked(&self, _daemon: &WireDaemonId, _serial: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_revocations_revokes_nothing() {
        let id = WireDaemonId::new("box").unwrap();
        assert!(!NoRevocations.is_revoked(&id, "1fa0"));
        let source: &dyn RevocationSource = &NoRevocations;
        assert!(!source.is_revoked(&id, "0"));
    }
}
