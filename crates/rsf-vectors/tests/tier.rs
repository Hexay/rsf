use std::path::Path;

use rsf_vectors::tier::{Corpus, Origin, lost, origin};
use rsf_vectors::{Vector, format::parse};
use serde_json::{Value, json};

/// `flags` is the only field BaseEntity.IsOnFire reads.
fn vector(f: &str, v: Value, dir: &str) -> Vector {
    let line = json!({ "fn": f, "ent": 9, "src": "t#1", "pre": { "nodes": [{ "id": 9, "type": "RHIB", "v": v }] }, "post": {} });
    parse(&line.to_string(), Path::new(dir)).unwrap_or_else(|e| panic!("{e}"))
}

fn state(v: Value) -> Vector {
    vector("BaseEntity.IsOnFire", v, "/x/data/vectors")
}

fn corpus(vs: &[Vector]) -> Corpus {
    let mut c = Corpus::default();
    vs.iter().for_each(|v| c.add(v));
    c
}

fn judged(v: &Vector) -> (Origin, usize) {
    let seen = [state(json!({ "flags": 0, "health": 1 })), state(json!({ "flags": 6, "health": 5 }))];
    let t = corpus(&seen).judge(v).unwrap_or_else(|e| panic!("{e}"));
    (t.origin, t.differs)
}

#[test]
fn one_changed_field_is_judged_by_its_value() {
    assert_eq!(judged(&state(json!({ "flags": 0, "health": 1 }))), (Origin::Plausible, 0));
    assert_eq!(judged(&state(json!({ "flags": 4, "health": 1 }))), (Origin::Plausible, 1), "one bit flipped");
    assert_eq!(judged(&state(json!({ "flags": i32::MIN, "health": 1 }))), (Origin::Plausible, 1), "the sign bit flipped");
    assert_eq!(judged(&state(json!({ "flags": 25, "health": 1 }))), (Origin::Unlikely, 1), "three bits, never recorded");
    assert_eq!(judged(&state(json!({ "flags": null, "health": 1 }))), (Origin::Unlikely, 1), "a null no recording has");
}

#[test]
fn a_field_the_fn_cannot_read_does_not_count() {
    assert_eq!(judged(&state(json!({ "flags": 6, "health": 77 }))), (Origin::Plausible, 0));
}

#[test]
fn several_fields_need_one_recording_showing_them_together() {
    // no row in reads.tsv: every field counts
    let v = |a: i64, b: i64| vector("No.Such", json!({ "a": a, "b": b, "c": 0 }), "/x/data/vectors");
    let other = vector("No.Other", json!({ "a": 7, "b": 8, "c": 5 }), "/x/data/vectors");
    let c = corpus(&[v(0, 0), v(1, 0), v(0, 1), other]);
    let origin = |x: &Vector| c.judge(x).map(|t| t.origin);
    assert_eq!(origin(&v(7, 8)), Ok(Origin::Plausible));
    assert_eq!(origin(&v(7, 9)), Ok(Origin::Unlikely));
}

#[test]
fn the_generators_label_only_lowers_but_for_one_flipped_flag() {
    let with = |tier: &str, flags: i64| {
        let mut v = state(json!({ "flags": flags, "health": 1 }));
        v.tier = Some(tier.into());
        v
    };
    assert_eq!(judged(&with("Seen", 25)).0, Origin::Unlikely);
    assert_eq!(judged(&with("Guess", 6)).0, Origin::Unlikely);
    assert_eq!(judged(&with("Edge", 4)).0, Origin::Plausible);
    assert!(Corpus::default().judge(&with("Likely", 0)).is_err());
}

#[test]
fn only_a_capture_is_recorded() {
    let v = json!({ "flags": 0 });
    assert_eq!(origin(&state(v.clone())), Some(Origin::Recorded));
    assert_eq!(origin(&vector("BaseEntity.IsOnFire", v.clone(), "/any/out/gen/vec/a")), None, "a generated state without a verdict");
    let mut made = state(v);
    made.oracle = true;
    assert_eq!(origin(&made), None);
}

#[test]
fn a_value_the_old_tap_lost_is_a_changed_field() {
    let at = |v: Value| {
        let mut v = vector("No.Such", v, "");
        v.pre.nodes[0].ty = "ElevatorStatic".into();
        parse(&serde_json::to_string(&v).unwrap_or_default(), Path::new("")).unwrap_or_else(|e| panic!("{e}"))
    };
    let v = at(json!({ "Floor": 1, "liftEntity": null }));
    assert_eq!(lost(&v), ["ElevatorStatic.liftEntity"]);
    let t = corpus(&[at(json!({ "Floor": 1, "liftEntity": null }))]).judge(&v);
    assert_eq!(t.map(|t| (t.origin, t.differs)), Ok((Origin::Unlikely, 1)));
    assert!(lost(&at(json!({ "liftEntity": null, "liftEntity.uid": 0 }))).is_empty(), "its uid says what it held");
}
