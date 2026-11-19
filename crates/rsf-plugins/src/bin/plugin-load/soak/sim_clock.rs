//! `--sim-seconds`: the bots stop once the server's sim clock reaches it, read from the counting
//! host's `$RSF_HOOK_COUNTS` snapshot (rewritten every 10 s): OnTick runs at `server.tickrate` 10/s.
//! A lockstep server runs slower than the wall, so this matches a real-time reference's sim time.

const TICKRATE: u64 = 10;

/// Whether the run has reached `sim_seconds` of sim time; never without both.
pub fn reached(sim_seconds: Option<u64>) -> bool {
    let (Some(s), Some(path)) = (sim_seconds, std::env::var_os("RSF_HOOK_COUNTS")) else { return false };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    ticks(&text) >= s * TICKRATE
}

fn ticks(counts: &str) -> u64 {
    counts.lines().find_map(|l| l.strip_prefix("OnTick\t")).and_then(|n| n.trim().parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ticks_from_snapshot() {
        assert_eq!(super::ticks("OnServerSave\t1\nOnTick\t2484\nOnTickX\t9\n"), 2484);
        assert_eq!(super::ticks("OnTicks\t5\n"), 0);
    }
}
