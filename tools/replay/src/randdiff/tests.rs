use std::path::PathBuf;

use super::ab::{self, Kind};
use super::{Log, Rec};

fn sim(i: u64, site: &str, at: &str, s0: u32) -> Rec {
    Rec {
        t: 100.0 + i as f64,
        site: site.into(),
        s0: [s0, 0, 0, 0],
        s1: [s0 + 1, 0, 0, 0],
        source: Some("sim".into()),
        n: Some(1),
        i: Some(i),
        at: Some(at.into()),
        ..Rec::default()
    }
}

fn log(recs: Vec<Rec>) -> Log {
    Log { path: PathBuf::from("x"), recs, boot: 100.0, ours: true }
}

#[test]
fn an_inserted_startup_draw_is_named_and_the_shift_counted() {
    let base = log(vec![sim(0, "Ballista.Jitter", "a.rs:1", 1), sim(1, "AntiHack.T", "b.rs:2", 2), sim(2, "Loot.Roll", "c.rs:3", 3)]);
    let new = log(vec![
        sim(0, "LootContainer.StartLootRefreshCountdown", "refresh.rs:29", 1),
        sim(1, "Ballista.Jitter", "a.rs:1", 5),
        sim(2, "AntiHack.T", "b.rs:2", 6),
        sim(3, "Loot.Roll", "c.rs:3", 7),
    ]);
    let d = ab::diff(&base, &new);
    let Some(p) = d.sim.as_ref() else { panic!("no parting") };
    assert_eq!((p.index, &p.kind), (0, &Kind::OnlyB(1)));
    assert_eq!(p.b.as_ref().map(|r| r.site.as_str()), Some("LootContainer.StartLootRefreshCountdown"));
    assert_eq!(d.shifted.values().sum::<usize>(), 3);
    let (text, _, clean) = d.render();
    assert!(!clean && text.contains("B has 1 extra record"), "{text}");
}

#[test]
fn identical_logs_do_not_part() {
    let a = log(vec![sim(0, "X", "a.rs:1", 1)]);
    let b = log(vec![sim(0, "X", "a.rs:1", 1)]);
    let d = ab::diff(&a, &b);
    assert!(d.first.is_none() && d.sim.is_none());
}

#[test]
fn a_one_line_source_shift_is_the_same_place() {
    let a = log(vec![sim(0, "X", "crates/a.rs:10", 1), sim(1, "Y", "b.rs:1", 2)]);
    let b = log(vec![sim(0, "X", "crates/a.rs:11", 1), sim(1, "Y", "b.rs:1", 2)]);
    let d = ab::diff(&a, &b);
    assert!(d.first.is_none() && d.sim.is_none());
    assert_eq!(a.recs[0].at_file(), Some("crates/a.rs"));
    let other = log(vec![sim(0, "X", "crates/c.rs:10", 1), sim(1, "Y", "b.rs:1", 2)]);
    assert!(ab::diff(&a, &other).sim.is_some(), "another file still parts");
}

#[test]
fn a_reordered_pair_is_a_parting_of_different_draws() {
    let a = log(vec![sim(0, "X", "a.rs:1", 1), sim(1, "Y", "b.rs:1", 2)]);
    let b = log(vec![sim(0, "Y", "b.rs:1", 1), sim(1, "X", "a.rs:1", 2)]);
    let Some(p) = ab::diff(&a, &b).sim else { panic!("no parting") };
    assert_eq!(p.index, 0);
    assert_ne!(p.kind, Kind::Changed);
}
