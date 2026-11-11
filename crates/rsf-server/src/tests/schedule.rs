//! Fixed-rate deadlines and settings.

use std::time::Duration;

use crate::config::ServerConfig;
use crate::schedule::FixedRate;

const MS: Duration = Duration::from_millis(1);

#[test]
fn fixed_rate_runs_on_its_grid_and_skips_missed_runs() {
    let mut r = FixedRate::new(100 * MS, Duration::ZERO);
    assert!(r.due(Duration::ZERO));
    assert!(!r.due(50 * MS));
    assert!(r.due(100 * MS));
    assert_eq!(r.next(), 200 * MS);
    // 150 ms late: one run, and the next deadline is a full period from now, not a backlog.
    assert!(r.due(350 * MS));
    assert!(!r.due(351 * MS));
    assert_eq!(r.next(), 450 * MS);
    // Slightly late keeps the grid.
    assert!(r.due(460 * MS));
    assert_eq!(r.next(), 550 * MS);
}

#[test]
fn settings_parse_vanilla_style() {
    let args = [
        "+server.port",
        "28955",
        "+player.tickrate_sv",
        "30",
        "+rsf.map",
        "x/proceduralmap.1000.1.289.map",
        "+server.leveltransfer",
        "0",
        "+rsf.spawn",
        "10,-20",
        "+rsf.query",
        "false",
    ];
    let c = ServerConfig::from_args(args.iter().map(|s| s.to_string())).unwrap();
    assert_eq!(c.bind.port(), 28955);
    assert_eq!(c.network_period(), Duration::from_secs(1) / 30);
    assert!(!c.level_transfer && !c.query);
    assert_eq!(c.spawn_hint, Some((10.0, -20.0)));
    let low = ["+player.tickrate_sv", "4", "+rsf.map", "x.map"].map(String::from);
    assert_eq!(
        ServerConfig::from_args(low).unwrap().player_tickrate,
        16,
        "vanilla clamps to 16..=128"
    );
    assert!(
        ServerConfig::from_args(["+server.port".to_string(), "1".into()]).is_err(),
        "map required"
    );
    assert!(ServerConfig::from_args(["+server.nope".to_string(), "1".into()]).is_err());
}
