//! Join-target policy: loopback only. The user authorised the client against local vanilla servers
//! they run, never public ones (docs/design/M1.md); there is deliberately no override.

use std::net::{SocketAddr, ToSocketAddrs};

use crate::error::{ClientError, Result};

pub fn check_target(addr: SocketAddr) -> Result<SocketAddr> {
    if addr.ip().is_loopback() {
        Ok(addr)
    } else {
        Err(ClientError::NonLocalTarget(addr))
    }
}

/// Resolves `host:port`; every resolved address must be loopback (no DNS tricks). IPv4 preferred.
pub fn resolve_target(s: &str) -> Result<SocketAddr> {
    let addrs: Vec<SocketAddr> = s
        .to_socket_addrs()
        .map_err(|e| ClientError::BadTarget(format!("{s}: {e}")))?
        .collect();
    if let Some(bad) = addrs.iter().find(|a| !a.ip().is_loopback()) {
        return Err(ClientError::NonLocalTarget(*bad));
    }
    addrs
        .iter()
        .find(|a| a.is_ipv4())
        .or(addrs.first())
        .copied()
        .ok_or_else(|| ClientError::BadTarget(format!("{s}: no addresses")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_only() {
        assert!(resolve_target("127.0.0.1:28945").is_ok());
        assert!(resolve_target("[::1]:28945").is_ok());
        for bad in [
            "10.0.0.5:28015",
            "192.168.1.2:28015",
            "8.8.8.8:28015",
            "0.0.0.0:28015",
        ] {
            assert!(
                matches!(resolve_target(bad), Err(ClientError::NonLocalTarget(_))),
                "{bad}"
            );
        }
        assert!(matches!(
            resolve_target("nonsense"),
            Err(ClientError::BadTarget(_))
        ));
    }
}
