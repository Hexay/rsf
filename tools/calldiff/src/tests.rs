use serde_json::{Map, Value, json};

use super::align::{Blind, Kind, Paired, reorder};
use super::load::{Call, Frame, fold_key, merge_partials, nest};
use super::structural::Skip;
use super::window::Window;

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
    let mut fr = frame(vec![c(0, "S.Sleeping", 0, 5, json!({})), c(1, "B.FindSleeping", 1, 5, json!({})), c(2, "B.X", 2, 5, json!({})), c(3, "B.FindSleeping", 0, 5, json!({}))]);
    let pairs = [("B.FindSleeping".to_owned(), "S.Sleeping".to_owned())].into_iter().collect();
    super::fns_json::drop_inlined(&mut fr, &pairs);
    let shape: Vec<(&str, Option<usize>)> = fr.calls.iter().map(|c| (c.f.as_str(), c.parent)).collect();
    assert_eq!(shape, [("S.Sleeping", None), ("B.X", Some(0)), ("B.FindSleeping", None)]);
}

#[test]
fn an_unrecorded_value_differs_from_nothing() {
    let lost = json!({"$unrecorded": "System.Action"});
    assert!(super::same(&lost, &json!(3), &ident) && super::same(&json!([1, lost]), &json!([1, null]), &ident));
    assert!(!super::same(&json!([2, lost]), &json!([1, null]), &ident) && !super::same(&json!(null), &json!(3), &ident));
}

fn c(seq: u64, f: &str, depth: u32, ent: u64, v: Value) -> Call {
    let v: Map<String, Value> = v.as_object().cloned().unwrap_or_default();
    Call { seq, f: f.into(), depth, ent: Some(ent), user: None, v, stack: Vec::new(), parent: None, loose: false, vector: false }
}

fn frame(mut calls: Vec<Call>) -> Frame {
    nest(&mut calls);
    Frame { f: vec![0], calls }
}

fn ident(x: u64) -> Option<u64> {
    Some(x)
}

/// Frames (vanilla's and ours' calls at each key) through the window: (frames, moved, reorders).
fn run(fr: Vec<(f32, Vec<Call>, Vec<Call>)>, ids: &dyn Fn(u64) -> Option<u64>, shift: f32) -> (Vec<Paired>, usize, usize) {
    let blind = Blind::new();
    let mut w = Window::new(ids, &blind, shift);
    let mut out = Vec::new();
    for (t, v, o) in fr {
        out.extend(w.push(t.to_bits(), frame(v), frame(o)));
    }
    out.extend(w.finish());
    let reorders = out.iter().filter(|p| reorder(p).is_some()).count();
    (out, w.moved, reorders)
}

#[test]
fn ret_only_difference_gives_way_to_the_callee_that_caused_it() {
    // vanilla: Pickup → Ideal(ret=wear); ours: Pickup → Ideal(ret=belt): the parent's ret differs too
    let v = vec![c(0, "P.Pickup", 0, 7, json!({"ret": 1})), c(1, "P.Ideal", 1, 7, json!({"ret": "wear"}))];
    let o = vec![c(10, "P.Pickup", 0, 7, json!({"ret": 2})), c(11, "P.Ideal", 1, 7, json!({"ret": "belt"}))];
    let (fr, ..) = run(vec![(1.0, v, o)], &ident, 0.6);
    assert_eq!(fr[0].first(&Skip::default()), Some(Kind::Unequal { v: 1, o: 1, fields: vec!["ret".into()] }));
}

#[test]
fn a_missing_callee_is_named_with_its_caller_path() {
    let v = vec![c(0, "B.Respawn", 0, 5, json!({})), c(1, "B.UpdateNetworkGroup", 1, 5, json!({"ret": true})), c(2, "B.SendNetworkUpdate", 1, 5, json!({}))];
    let o = vec![c(0, "B.Respawn", 0, 5, json!({})), c(1, "B.SendNetworkUpdate", 1, 5, json!({}))];
    let (fr, ..) = run(vec![(2.0, v, o)], &ident, 0.6);
    assert_eq!(fr[0].first(&Skip::default()), Some(Kind::Missing { v: 1 }));
    assert_eq!(super::load::path(&fr[0].v.calls, 1)[0].f, "B.Respawn");
}

#[test]
fn a_one_frame_shift_is_moved_and_order_is_reported_not_counted() {
    let v1 = vec![c(0, "A.X", 0, 1, json!({})), c(1, "A.Y", 0, 2, json!({}))];
    let o1 = vec![c(0, "A.Y", 0, 2, json!({})), c(1, "A.X", 0, 1, json!({})), c(2, "A.Z", 0, 3, json!({}))];
    let (fr, moved, reorders) = run(vec![(1.0, v1, o1), (1.5, vec![c(2, "A.Z", 0, 3, json!({}))], vec![])], &ident, 0.6);
    assert_eq!((moved, reorders), (1, 1));
    assert!(fr.iter().all(|p| p.first(&Skip::default()).is_none()));
}

#[test]
fn the_window_holds_a_frame_until_no_later_one_is_within_shift() {
    // ours makes Z 0.4 s late, past three frames: still moved, and every frame comes out once, in order
    let keys = [1.0, 1.1, 1.2, 1.3, 1.4, 2.0];
    let fr: Vec<_> = keys.iter().map(|&t| (t, if t == 1.0 { vec![c(0, "A.Z", 0, 3, json!({}))] } else { vec![] }, if t == 1.4 { vec![c(0, "A.Z", 0, 3, json!({}))] } else { vec![] })).collect();
    let (out, moved, _) = run(fr, &ident, 0.45);
    assert_eq!(moved, 1);
    assert_eq!(out.iter().map(Paired::t).collect::<Vec<_>>(), keys);
    assert!(out.iter().all(|p| p.missing.is_empty() && p.extra.is_empty()));
}

#[test]
fn stepdiff_replays_a_vector_record_else_names_its_probe_file() {
    let mut v = c(41, "VehicleModuleStorage.Hurt", 0, 5, json!({"info": 3, "ret": null}));
    let o = c(7, "VehicleModuleStorage.Hurt", 0, 5, json!({"info": 4, "ret": null}));
    let probe = std::path::Path::new("/nonexistent/r2/probe.jsonl");
    let at = |v: Call| run(vec![(1.0, vec![v], vec![o.clone()])], &ident, 0.0).0.remove(0);
    let k = Kind::Unequal { v: 0, o: 0, fields: vec!["info".into()] };
    let bare = super::stepdiff::lines(probe, &at(v.clone()), &k).join("");
    assert!(bare.contains("--probes data/vector-probes/server/hurt-crude.toml"), "{bare}");
    v.vector = true;
    let p = at(v);
    assert_eq!(super::stepdiff::lines(probe, &p, &k), ["  stepdiff: task stepdiff -- VehicleModuleStorage.Hurt --input /nonexistent/r2/probe.jsonl#41"]);
    let r = super::stepdiff::record(probe, probe, None, &p, &k);
    assert_eq!((r["input"].as_str(), r["args"]["info"].as_u64(), r["ours"]["args"]["info"].as_u64()), (Some("/nonexistent/r2/probe.jsonl#41"), Some(3), Some(4)));
}

#[test]
fn ours_steps_fold_onto_the_latest_vanilla_frame_and_ids_go_through_the_map() {
    assert_eq!(fold_key(&[0.9, 1.0, 1.5], 1.0005), Some(1.0));
    assert_eq!(fold_key(&[0.9, 1.0, 1.5], 0.5), None);
    let map = |x: u64| Some(x + 800);
    let (fr, ..) = run(vec![(1.0, vec![c(0, "A.X", 0, 100, json!({"other": 101}))], vec![c(0, "A.X", 0, 900, json!({"other": 901}))])], &map, 0.6);
    assert!(fr[0].first(&Skip::default()).is_none());
}
