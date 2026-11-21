//! RCON's IP bans: permanent networks (`rcon-bans.cfg`, `rcon.ban_ip`) and the temporary ban an
//! address earns by failing the password too often (`Facepunch.Rcon.Listener`).

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// `Listener.MaxPasswordFailures`.
pub const MAX_PASSWORD_FAILURES: u32 = 5;
/// `Listener.BanDuration`.
pub const BAN_DURATION: Duration = Duration::from_secs(300);

/// `Listener.IPNetwork`: an IPv4 address and prefix; equal when address and prefix are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IpNetwork {
    pub addr: Ipv4Addr,
    pub prefix: u8,
}

impl IpNetwork {
    /// port: Listener.IPNetwork..ctor — `a.b.c.d` or `a.b.c.d/n` (n ≤ 32).
    #[crate::probe::hit]
    pub fn parse(s: &str) -> Option<Self> {
        let (addr, prefix) = match s.split_once('/') {
            Some((a, p)) => (a, p.parse::<u8>().ok().filter(|p| *p <= 32)?),
            None => (s, 32),
        };
        Some(Self {
            addr: addr.parse().ok()?,
            prefix,
        })
    }

    fn mask(&self) -> u32 {
        u32::MAX.checked_shl(32 - u32::from(self.prefix)).unwrap_or(0)
    }

    /// port: Listener.IPNetwork.Contains(IPAddress) — IPv6 clients only match through a mapped IPv4 address.
    #[crate::probe::hit]
    pub fn contains(&self, ip: IpAddr) -> bool {
        let v4 = match ip {
            IpAddr::V4(v) => v,
            IpAddr::V6(v) => match v.to_ipv4_mapped() {
                Some(v) => v,
                None => return false,
            },
        };
        let m = self.mask();
        u32::from(self.addr) & m == u32::from(v4) & m
    }
}

impl std::fmt::Display for IpNetwork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

/// `Listener.FailedIPData`.
#[derive(Debug, Default)]
struct Failed {
    attempts: u32,
    banned_until: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct Bans {
    /// `Listener.BansFile`; `None` keeps bans in memory (`rsf.cfgdir none`).
    file: Option<PathBuf>,
    networks: Vec<IpNetwork>,
    failed: HashMap<IpAddr, Failed>,
}

impl Bans {
    /// port: Listener.LoadBans — unparsable lines are logged and skipped.
    #[crate::probe::hit]
    pub fn load(file: Option<PathBuf>) -> Self {
        let mut networks = Vec::new();
        if let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            for line in text.lines() {
                match IpNetwork::parse(line.trim_end_matches('\r')) {
                    Some(n) => networks.push(n),
                    None => tracing::info!("RCON: Failed to load ban, skipping: {line}"),
                }
            }
        }
        Self {
            file,
            networks,
            failed: HashMap::new(),
        }
    }

    /// port: Listener.SaveBans — one network per `\n`-terminated line.
    #[crate::probe::hit]
    fn save(&self) {
        let Some(f) = &self.file else { return };
        let text: String = self.networks.iter().map(|n| format!("{n}\n")).collect();
        if let Err(e) = std::fs::write(f, text) {
            tracing::warn!("RCON: writing {}: {e}", f.display());
        }
    }

    /// port: Listener.BanIP (the ban half; the caller kicks matching clients).
    #[crate::probe::hit]
    pub fn ban(&mut self, net: IpNetwork) {
        self.networks.push(net);
        self.save();
    }

    /// port: Listener.UnbanIP — drops the address's failure record and an equal network.
    #[crate::probe::hit]
    pub fn unban(&mut self, text: &str, net: IpNetwork) -> bool {
        let failed = self.failed.keys().find(|ip| ip.to_string() == text).copied();
        let mut removed = failed.is_some_and(|ip| self.failed.remove(&ip).is_some());
        if let Some(i) = self.networks.iter().position(|n| *n == net) {
            self.networks.remove(i);
            removed = true;
        }
        if removed {
            self.save();
        }
        removed
    }

    /// port: Listener.ClearFailedIPData
    #[crate::probe::hit]
    pub fn clear_failed(&mut self) {
        self.failed.clear();
    }

    /// port: Listener.IsBannedIP — an expired temporary ban resets the address's attempts.
    #[crate::probe::hit]
    pub fn is_banned(&mut self, ip: IpAddr, now: Instant) -> bool {
        if self.networks.iter().any(|n| n.contains(ip)) {
            return true;
        }
        let f = self.failed.entry(ip).or_default();
        match f.banned_until {
            Some(t) if now < t => true,
            Some(_) => {
                *f = Failed::default();
                false
            }
            None => false,
        }
    }

    /// The failure half of port: Listener.OnConnection — true when this attempt bans the address.
    pub fn record_failure(&mut self, ip: IpAddr, now: Instant) -> bool {
        let f = self.failed.entry(ip).or_default();
        f.attempts += 1;
        if f.attempts < MAX_PASSWORD_FAILURES {
            return false;
        }
        f.banned_until = Some(now + BAN_DURATION);
        true
    }
}
