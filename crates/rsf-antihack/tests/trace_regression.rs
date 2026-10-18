//! Replays the committed vanilla oracle traces and pins each one's mismatch count: a trace fails
//! only if it gains mismatches (lower a pin by hand when a fix drops it). See docs/antihack/ANTIHACK.md.
//! Needs the gitignored map and collider bake under out/ (or RSF_MAP / RSF_COLLIDERS); skips without.

use std::path::{Path, PathBuf};

use rsf_antihack::Config;
use rsf_antihack::oracle::replay::{Options, config_for, replay};
use rsf_antihack::oracle::trace::load;
use rsf_antihack::oracle::{default_world_paths, load_world};

/// (trace, mismatches it is known to keep).
const TRACES: &[(&str, usize)] = &[];

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/traces")
}

#[test]
fn live_convars_are_the_ported_defaults() {
    for (name, _) in TRACES {
        let events = load(&dir().join(name)).unwrap_or_else(|e| panic!("{e}"));
        let (cfg, notes) = config_for(&events);
        assert!(notes.is_empty(), "{name}: {notes:?}");
        assert_eq!(cfg.diff(&Config::default()), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn replay_mismatches_do_not_grow() {
    let (map, lib) = default_world_paths();
    if !map.exists() || !lib.exists() {
        eprintln!(
            "skipping: {} or {} missing (task physics:bake)",
            map.display(),
            lib.display()
        );
        return;
    }
    let world = load_world(&map, &lib).unwrap_or_else(|e| panic!("{e}"));
    let mut failures = Vec::new();
    for (name, known) in TRACES {
        let events = load(&dir().join(name)).unwrap_or_else(|e| panic!("{e}"));
        let (cfg, _) = config_for(&events);
        let report = replay(&events, &world, cfg, Options::default());
        println!("{name}: {} (known {known})", report.summary());
        if report.total() > *known {
            let first: Vec<String> = report
                .mismatches
                .iter()
                .take(5)
                .map(|m| format!("f{} [{}] {}", m.frame, m.label, m.category))
                .collect();
            failures.push(format!(
                "{name}: {} mismatches, known {known}; first {first:?}",
                report.total()
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
