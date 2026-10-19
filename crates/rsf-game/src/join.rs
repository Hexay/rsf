//! `--connect` start-up: the session starts joining before the window opens, so the map can be
//! chosen from the server's `Approved` (`mapfind`) unless `--map` overrides it.

use crate::mapfind::{MapQuery, find_map, search_dirs};
use crate::net::live::{LiveLink, LiveOptions, spawn_live_thread};
use crossbeam_channel::{Receiver, RecvTimeoutError};
use rsf_net::Packet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// GiveUserInformation -> Approved, Steam auth and a queue included (rsf-client's join timeout).
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);

pub struct LiveJoin {
    pub rx: Receiver<Packet>,
    pub link: LiveLink,
    pub map: PathBuf,
}

/// Starts the session and waits for `Approved`; the map is `map_override` or the cached match.
pub fn start_live_join(
    opts: LiveOptions,
    map_override: Option<PathBuf>,
    client_bundles: Option<&Path>,
) -> Result<LiveJoin, String> {
    let target = opts.target.clone();
    let (rx, link) = spawn_live_thread(opts).map_err(|e| format!("--connect {target}: {e}"))?;
    let started = Instant::now();
    let approved = loop {
        if let Some(ended) = link.status().ended {
            return Err(format!("join {target} failed: {ended}"));
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Packet::Approved(a)) => break a,
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(format!(
                    "join {target} failed: {}",
                    link.status()
                        .ended
                        .unwrap_or_else(|| "session ended".into())
                ));
            }
        }
        if started.elapsed() > APPROVAL_TIMEOUT {
            return Err(format!(
                "join {target}: no Approved after {APPROVAL_TIMEOUT:?}"
            ));
        }
    };
    let q = MapQuery::from_approval(&approved);
    eprintln!(
        "approved by {target}: level \"{}\" size {} seed {} url \"{}\" checksum {}",
        q.level,
        q.size,
        q.seed,
        q.level_url,
        approved.0.checksum.as_deref().unwrap_or("")
    );
    let map = match map_override {
        Some(m) => m,
        None => find_map(&q, &search_dirs(client_bundles))?,
    };
    eprintln!("map {}", map.display());
    Ok(LiveJoin { rx, link, map })
}
