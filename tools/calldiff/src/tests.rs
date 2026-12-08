use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::align::{Kind, align, frames};
use super::load::{Call, Frame, Side, fold, merge_partials, nest};
use super::structural::Skip;

#[test]
fn ours_partial_ports_of_one_call_merge_into_the_outer() {
    // RespawnAt { RespawnAt (damage part) { X }, UpdateNetworkGroup }
    let mut calls = vec![c(0, "B.RespawnAt", 0, 5, json!({})), c(1, "B.RespawnAt", 1, 5, json!({})), c(2, "B.X", 2, 5, json!({})), c(3, "B.Ung", 1, 5, json!({}))];
    nest(&mut calls);
    merge_partials(&mut calls);
    let shape: Vec<(&str, u32, Option<usize>)> = calls.iter().map(|c| (c.f.as_str(), c.depth, c.parent)).collect();
    assert_eq!(shape, [("B.RespawnAt", 0, None), ("B.X", 1, Some(0)), ("B.Ung", 1, Some(0))]);
}

#[test]
fn a_callee_ours_inlines_into_its_caller_drops_from_vanilla_elsewhere_stays() {
    // SpawnPlayerSleeping { FindSleeping { X } }, FindSleeping
    let mut s = side(vec![(1.0, vec![c(0, "S.Sleeping", 0, 5, json!({})), c(1, "B.FindSleeping", 1, 5, json!({})), c(2, "B.X", 2, 5, json!({})), c(3, "B.FindSleeping", 0, 5, json!({}))])]);
    let pairs = [("B.FindSleeping".to_owned(), "S.Sleeping".to_owned())].into_iter().collect();
    super::fns_json::drop_inlined(&mut s, &pairs);
    let calls = &s.frames.values().next().unwrap().calls;
    let shape: Vec<(&str, Option<usize>)> = calls.iter().map(|c| (c.f.as_str(), c.parent)).collect();
    assert_eq!(shape, [("S.Sleeping", None), ("B.X", Some(0)), ("B.FindSleeping", None)]);
}

fn c(seq: u64, f: &str, depth: u32, ent: u64, v: Value) -> Call {
    let v: Map<String, Value> = v.as_object().cloned().unwrap_or_default();
    Call { seq, f: f.into(), depth, ent: Some(ent), user: None, v, stack: Vec::new(), parent: None, loose: false }
}

fn side(fr: Vec<(f32, Vec<Call>)>) -> Side {
    let mut s = Side::default();
    for (k, (t, mut calls)) in fr.into_iter().enumerate() {
        nest(&mut calls);
        calls.iter().for_each(|c| _ = s.fns.insert(c.f.clone()));
        s.frames.insert(t.to_bits(), Frame { f: vec![k as u64], calls });
    }
    s
}

fn fns(s: &[&str]) -> HashSet<String> {
    s.iter().map(|x| (*x).to_owned()).collect()
}

fn ident(x: u64) -> Option<u64> {
    Some(x)
}

#[test]
fn ret_only_difference_gives_way_to_the_callee_that_caused_it() {
    // vanilla: Pickup → Ideal(ret=wear); ours: Pickup → Ideal(ret=belt): the parent's ret differs too
    let v = side(vec![(1.0, vec![c(0, "P.Pickup", 0, 7, json!({"ret": 1})), c(1, "P.Ideal", 1, 7, json!({"ret": "wear"}))])]);
    let o = side(vec![(1.0, vec![c(10, "P.Pickup", 0, 7, json!({"ret": 2})), c(11, "P.Ideal", 1, 7, json!({"ret": "belt"}))])]);
    let r = align(frames(v, o, &fns(&["P.Pickup", "P.Ideal"])), &ident, 0.6);
    let first = r.frames[0].first(&Skip::default()).unwrap();
    assert_eq!(first, Kind::Unequal { v: 1, o: 1, fields: vec!["ret".into()] });
}

#[test]
fn a_missing_callee_is_named_with_its_caller_path() {
    let v = side(vec![(2.0, vec![c(0, "B.Respawn", 0, 5, json!({})), c(1, "B.UpdateNetworkGroup", 1, 5, json!({"ret": true})), c(2, "B.SendNetworkUpdate", 1, 5, json!({}))])]);
    let o = side(vec![(2.0, vec![c(0, "B.Respawn", 0, 5, json!({})), c(1, "B.SendNetworkUpdate", 1, 5, json!({}))])]);
    let r = align(frames(v, o, &fns(&["B.Respawn", "B.UpdateNetworkGroup", "B.SendNetworkUpdate"])), &ident, 0.6);
    let p = &r.frames[0];
    assert_eq!(p.first(&Skip::default()), Some(Kind::Missing { v: 1 }));
    assert_eq!(super::load::path(&p.v.calls, 1)[0].f, "B.Respawn");
}

#[test]
fn a_one_frame_shift_is_moved_and_order_is_reported_not_counted() {
    let v = side(vec![(1.0, vec![c(0, "A.X", 0, 1, json!({})), c(1, "A.Y", 0, 2, json!({}))]), (1.5, vec![c(2, "A.Z", 0, 3, json!({}))])]);
    let o = side(vec![(1.0, vec![c(0, "A.Y", 0, 2, json!({})), c(1, "A.X", 0, 1, json!({})), c(2, "A.Z", 0, 3, json!({}))]), (1.5, vec![])]);
    let r = align(frames(v, o, &fns(&["A.X", "A.Y", "A.Z"])), &ident, 0.6);
    assert_eq!(r.moved.len(), 1);
    assert_eq!(r.reorders.len(), 1);
    assert!(r.frames.iter().all(|p| p.first(&Skip::default()).is_none()));
}

#[test]
fn ours_steps_fold_onto_the_nearest_vanilla_frame_and_ids_go_through_the_map() {
    let v = side(vec![(1.0, vec![c(0, "A.X", 0, 100, json!({"other": 101}))])]);
    let o = side(vec![(1.0005, vec![c(0, "A.X", 0, 900, json!({"other": 901}))])]);
    let map = |x: u64| Some(x + 800);
    let o = fold(o, &[0.9, 1.0, 1.5]);
    let r = align(frames(v, o, &fns(&["A.X"])), &map, 0.6);
    assert_eq!(r.frames.len(), 1);
    assert!(r.frames[0].first(&Skip::default()).is_none());
}
