use serde_json::{Value, json};

use super::*;
use crate::format::Node;

fn vector(f: &str, enc: Option<u32>, ty: &str, v: Value, save: Option<&str>) -> Vector {
    let mut node = json!({ "id": 1, "type": ty, "v": v });
    if let Some(s) = save {
        node["save"] = s.into();
    }
    let mut line = json!({ "fn": f, "ent": 1, "src": "r#1", "pre": { "nodes": [node] }, "post": { "nodes": [{ "id": 1, "type": ty, "v": v }] } });
    if let Some(e) = enc {
        line["enc"] = e.into();
    }
    crate::format::parse(&line.to_string(), std::path::Path::new("")).unwrap_or_else(|e| panic!("{e}"))
}

fn keys(n: &Node) -> Vec<&str> {
    n.v.keys().map(String::as_str).collect()
}

#[test]
fn an_old_taps_null_goes_by_the_members_type() {
    let v = vector("A.B", None, "ElevatorStatic", json!({ "liftEntity": null, "liftEntity.uid": null, "Floor": null }), None);
    assert_eq!(keys(&v.pre.nodes[0]), ["Floor", "liftEntity.uid"], "a path to its uid was recorded right");
    assert_eq!(keys(&v.post.nodes[0]), ["Floor", "liftEntity.uid"]);
    assert_eq!(v.lost.iter().map(|l| l.key.as_str()).collect::<Vec<_>>(), ["liftEntity"]);
    let set = vector("A.B", None, "ElevatorStatic", json!({ "liftEntity": 5 }), None);
    assert!(set.lost.is_empty());
}

#[test]
fn the_fixed_taps_null_is_real_and_its_marker_is_not_a_value() {
    let v = vector("A.B", Some(3), "ElevatorStatic", json!({ "liftEntity": null, "x": { "$unrecorded": "Foo" }, "y": [1, { "$unrecorded": "Bar" }] }), None);
    assert_eq!(keys(&v.pre.nodes[0]), ["liftEntity"]);
    assert_eq!(keys(&v.post.nodes[0]), ["liftEntity", "x"], "written and not null");
    assert_eq!(v.lost.iter().map(|l| l.ty.as_str()).collect::<Vec<_>>(), ["Foo", "Bar"]);
}

#[test]
fn a_flag_the_tap_itself_reset_is_dropped_without_blocking() {
    let v = vector("A.B", None, "BasePlayer", json!({ "_playerStateDirty": true }), None);
    assert!(keys(&v.pre.nodes[0]).is_empty() && v.lost.is_empty());
}

#[test]
fn a_fn_that_reads_one_is_refused_unless_something_else_tells_it() {
    let at = |v: Value, save| blocked(&vector("Elevator.Save", None, "ElevatorStatic", v, save));
    assert_eq!(reason::group(&at(json!({ "liftEntity": null }), None).unwrap_or_default()), "unrecorded: Elevator.liftEntity");
    assert_eq!(at(json!({ "liftEntity": null }), Some("")), None, "the save has it");
    assert_eq!(at(json!({ "liftEntity": null, "liftEntity.uid": 7 }), None), None, "its uid was recorded");
    assert_eq!(blocked(&vector("BaseEntity.HasSlot", None, "ElevatorStatic", json!({ "liftEntity": null }), None)), None, "it doesn't read it");
}
