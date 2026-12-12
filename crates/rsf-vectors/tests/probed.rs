//! A capture is (vector dir, run): two dirs' `r2` runs keep separate probed sets.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Port};
use rsf_vectors::run::{load_dir, run_all};

/// Unported everywhere; remembers the probed set each fn was offered.
#[derive(Default)]
struct Spy(RefCell<BTreeMap<String, HashSet<String>>>);

impl Port for Spy {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        self.0.borrow_mut().insert(v.f.clone(), probed.clone());
        None
    }
}

fn line(f: &str, callee: &str) -> String {
    format!(r#"{{"fn":"{f}","ent":1,"pre":{{"nodes":[]}},"post":{{"nodes":[]}},"calls":[{{"fn":"{callee}","ent":1}}],"src":"r2#1"}}"#)
}

#[test]
fn dirs_sharing_a_run_name_keep_their_own_probed_sets() {
    let root = std::env::temp_dir().join(format!("rsf-vectors-probed-{}", std::process::id()));
    for (dir, f, callee) in [("gather", "BaseMelee.DoAttack", "ResourceDispenser.ScaleDamage"), ("horse", "RidableHorse.Hurt", "BaseCombatEntity.Hurt")] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
        std::fs::write(root.join(dir).join(format!("{f}.jsonl")), line(f, callee)).unwrap();
    }
    let vectors = load_dir(&root).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    let spy = Spy::default();
    run_all(&vectors, &spy);
    let seen = spy.0.borrow();
    let horse = &seen["RidableHorse.Hurt"];
    assert!(horse.contains("BaseCombatEntity.Hurt"), "{horse:?}");
    assert!(!horse.contains("ResourceDispenser.ScaleDamage"), "gather's r2 callee armed for horse's r2: {horse:?}");
    assert!(!seen["BaseMelee.DoAttack"].contains("RidableHorse.Hurt"));
}
