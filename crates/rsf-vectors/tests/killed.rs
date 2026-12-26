//! Killed nodes in captures whose exit snapshot lost the net id (rsf_vectors::killed).
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Outcome, Port, check};
use rsf_vectors::killed::{pair, unpaired};
use serde_json::{Value, json};

struct Kills(Vec<u64>);

impl Port for Kills {
    fn run(&self, _: &Vector, _: &HashSet<String>) -> Option<Result<Observed, String>> {
        Some(Ok(Observed { destroyed: self.0.iter().copied().collect(), ..Default::default() }))
    }
}

fn node(id: Option<u64>, ty: &str, destroyed: bool) -> Value {
    json!({"id": id, "type": ty, "v": {}, "destroyed": destroyed})
}

fn vector(pre: Vec<Value>, post: Vec<Value>) -> Vector {
    let mut v: Vector = serde_json::from_value(json!({"fn": "AutoTurret.TargetTick", "ent": 1, "pre": {"nodes": pre}, "post": {"nodes": post}})).unwrap();
    pair(&mut v);
    v
}

/// sentry-target#112303's shape: the target's held items die, the turret is unchanged.
fn held_items_die() -> Vector {
    vector(
        vec![node(Some(1), "NPCAutoTurret", false), node(Some(2), "ScarecrowNPC", false), node(Some(3), "BaseMelee", false), node(Some(4), "GrenadeWeapon", false)],
        vec![node(Some(2), "ScarecrowNPC", false), node(None, "BaseMelee", true), node(None, "GrenadeWeapon", true)],
    )
}

#[test]
fn a_killed_node_takes_its_pre_id() {
    let v = held_items_die();
    assert_eq!(v.post.nodes[1].id, Some(3));
    assert_eq!(v.post.nodes[2].id, Some(4));
    assert_eq!(unpaired(&v), None);
    assert_eq!(check(&Kills(vec![3, 4]), &v, &HashSet::new()), Outcome::Pass);
    assert!(matches!(check(&Kills(vec![3]), &v, &HashSet::new()), Outcome::Fail(e) if e.contains("GrenadeWeapon#4: vanilla killed it")));
}

#[test]
fn one_of_two_same_type_is_ambiguous() {
    let v = vector(vec![node(Some(1), "NPCAutoTurret", false), node(Some(3), "BaseMelee", false), node(Some(4), "BaseMelee", false)], vec![node(None, "BaseMelee", true)]);
    assert_eq!(v.post.nodes[0].id, None);
    assert!(matches!(check(&Kills(vec![3]), &v, &HashSet::new()), Outcome::Skip(r) if r.contains("BaseMelee")));
}

#[test]
fn diff_order_must_match_pre_order() {
    // the killed node sits after #4 in post, but its only candidate #3 comes before #4 in pre
    let v = vector(vec![node(Some(1), "T", false), node(Some(3), "BaseMelee", false), node(Some(4), "ScarecrowNPC", false)], vec![node(Some(4), "ScarecrowNPC", false), node(None, "BaseMelee", true)]);
    assert_eq!(v.post.nodes[1].id, None);
    assert!(unpaired(&v).is_some());
}

#[test]
fn dead_before_the_call_is_not_a_kill() {
    let v = vector(vec![node(Some(1), "NPCAutoTurret", false), node(None, "ScarecrowNPC", true)], vec![node(None, "ScarecrowNPC", true)]);
    assert_eq!(unpaired(&v), None);
    assert_eq!(check(&Kills(vec![]), &v, &HashSet::new()), Outcome::Pass);
}

#[test]
fn extract_pairs_raw_records_by_position() {
    let dir = std::env::temp_dir().join(format!("rsf-vectors-killed-{}", std::process::id()));
    let run = dir.join("run");
    std::fs::create_dir_all(&run).unwrap();
    let rec = json!({"t": 0, "seq": 5, "fn": "AutoTurret.TargetTick", "depth": 0, "ent": 1, "v": {},
        "pre": {"nodes": [node(Some(1), "NPCAutoTurret", false), node(Some(3), "BaseMelee", false), node(Some(9), "BaseMelee", false)]},
        "post": {"nodes": [node(Some(1), "NPCAutoTurret", false), node(None, "BaseMelee", true), node(Some(9), "BaseMelee", false)]}});
    std::fs::write(run.join("probe.jsonl"), format!("{rec}\n")).unwrap();
    let out = dir.join("out");
    rsf_vectors::extract::extract(&run.join("probe.jsonl"), &out, &rsf_vectors::extract::Options { cap: 4, per_shape: 4, map: None, around: false }).unwrap();
    let v = &rsf_vectors::format::load(&out.join("AutoTurret.TargetTick.jsonl")).unwrap()[0];
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(v.post.nodes.len(), 1);
    assert_eq!((v.post.nodes[0].id, v.post.nodes[0].destroyed), (Some(3), true));
}
