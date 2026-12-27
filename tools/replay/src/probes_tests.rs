use serde_json::json;

use super::*;

fn rec(t: f64, seq: u64, f: &str, ent: Option<u64>, user: Option<u64>, v: Value) -> Rec {
    let Value::Object(v) = v else { panic!("v: {v}") };
    let v = v.into_iter().collect();
    Rec { t, seq, f: f.into(), ent, user, v, depth: 0, loose: false, capped: false, skip: false, cap_end: t.floor() + 1.0, pre: None }
}

/// A vector probe's `skip` record has no `t`: dropped, the rest still load.
#[test]
fn skip_records_load_as_nothing() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("replay-probes-skip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("probe.jsonl");
    let lines = [
        r#"{"seq":76,"fn":"NPCNetworking.SaveComponent","depth":0,"skip":true}"#,
        r#"{"t":1795461939.5,"seq":77,"fn":"NPCNetworking.SaveComponent","depth":0,"ent":12638,"user":null,"v":{}}"#,
    ];
    std::fs::write(&path, lines.join("\n")).map_err(|e| e.to_string())?;
    let recs = load(&path);
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    assert_eq!(recs?.iter().map(|r| r.seq).collect::<Vec<_>>(), [77]);
    Ok(())
}

const U: u64 = 76_561_190_000_000_000;
const FRAME: f64 = 1.0 / 240.0;
const ALL: Scope = Scope { instrumented: None, unseen: None, frame: FRAME };

/// Two actions of one member: vanilla at 100.0/100.5, ours at 1000.0/1000.4.
fn slots() -> Vec<Slot> {
    vec![
        Slot { member: 0, n: 0, user: U, van: (100.0, 100.5), ours: (1000.0, 1000.4) },
        Slot { member: 0, n: 1, user: U, van: (100.5, 102.0), ours: (1000.4, 1001.9) },
    ]
}

/// Vanilla's entity 500 is ours' 9.
fn ids(_: usize, v: u64) -> Option<u64> {
    (v == 500).then_some(9)
}

#[test]
fn pairs_per_action_and_reports_the_first_unequal_field() {
    let los = |t, seq, ent, pos: &str, ret| rec(t, seq, "Planner.HasLineOfSight", Some(ent), Some(U), json!({ "deployPos": [pos, "0x0"], "ret": ret }));
    let van = vec![
        los(100.1, 0, 500, "0x3f800000", true),
        los(100.2, 1, 500, "0x3f800000", true),
        los(100.6, 2, 500, "0x3f800000", true),
        los(100.7, 3, 500, "0x40000000", false),
    ];
    let ours = vec![
        los(1000.1, 10, 9, "0x3f800000", true),
        los(1000.2, 11, 9, "0x3f800000", true),
        los(1000.5, 12, 9, "0x3f800000", true),
        los(1000.6, 13, 9, "0x40000001", true),
    ];
    let d = diff(&van, &ours, &slots(), &ids, &ALL);
    assert_eq!((d.totals.paired, d.totals.unequal, d.totals.unpaired_vanilla, d.totals.unpaired_ours), (4, 1, 0, 0));
    assert!(!d.first.contains_key(&0));
    let u = &d.first[&1];
    assert_eq!((u.kind, u.field.as_str(), u.seq), ("unequal", "deployPos", (Some(3), Some(13))));
    assert_eq!(u.fields, ["deployPos", "ret"], "inputs before ret");
    assert_eq!((u.vanilla.clone(), u.ours.clone()), (json!(["0x40000000", "0x0"]), json!(["0x40000001", "0x0"])));
}

#[test]
fn user_less_records_go_to_the_latest_window_and_count_unpaired_and_outside() {
    let aim = |t, seq, ent, user| rec(t, seq, "BallistaGun.RotateBallista", Some(ent), user, json!({ "dt": "0x3c75c28f" }));
    let van = vec![aim(100.6, 0, 500, None), aim(100.7, 1, 500, None), aim(99.0, 2, 500, None), aim(100.8, 3, 500, Some(U + 1))];
    let ours = vec![aim(1000.5, 0, 9, None)];
    let d = diff(&van, &ours, &slots(), &ids, &ALL);
    let t = &d.totals;
    assert_eq!((t.paired, t.unequal, t.unpaired_vanilla, t.unpaired_ours), (1, 0, 1, 0));
    assert_eq!((t.outside_vanilla, t.outside_ours), (2, 0), "before the first window; another player's");
    assert_eq!((d.first[&1].kind, d.first[&1].seq), ("vanilla only", (Some(1), None)));
}

#[test]
fn a_call_ours_skipped_ranks_before_a_later_unequal_one() {
    let a = |t, seq, x: i32| rec(t, seq, "A.F", None, Some(U), json!({ "x": x }));
    let b = |t, seq| rec(t, seq, "A.G", None, Some(U), json!({}));
    let van = vec![a(100.6, 0, 1), b(100.7, 1), a(100.8, 2, 2)];
    let ours = vec![a(1000.5, 0, 1), a(1000.6, 1, 3)];
    let d = diff(&van, &ours, &slots(), &ids, &ALL);
    assert_eq!((d.first[&1].f.as_str(), d.first[&1].kind), ("A.G", "vanilla only"));
}

/// hunt-1: a gun no one rides ticks (and drifts) in every window; the member's own differing call
/// names the action, the gun only when nothing of the member's differs.
#[test]
fn the_members_own_call_ranks_before_an_earlier_ownerless_one() {
    let gun = |t, seq, ent, x: i32| rec(t, seq, "BallistaGun.CanRotate", Some(ent), None, json!({ "ret": x }));
    let own = |t, seq, x: i32| rec(t, seq, "A.F", None, Some(U), json!({ "x": x }));
    let van = vec![gun(100.6, 0, 500, 1), own(100.7, 1, 1), gun(100.1, 2, 500, 1)];
    let ours = vec![gun(1000.5, 0, 9, 0), own(1000.6, 1, 2), gun(1000.1, 2, 9, 0)];
    let d = diff(&van, &ours, &slots(), &ids, &ALL);
    assert_eq!(d.first[&1].f, "A.F");
    assert_eq!(d.first[&0].f, "BallistaGun.CanRotate");
}

/// hunt-13 s38: ours dispatched the action after a tick vanilla counted in it.
#[test]
fn an_ownerless_tick_carries_over_a_boundary_ours_dispatched_late() {
    let gun = |t, seq, ent| rec(t, seq, "BallistaGun.CanRotate", Some(ent), None, json!({ "ret": false }));
    let van = [gun(100.3, 0, 500), gun(100.55, 1, 500)];
    let d = diff(&van, &[gun(1000.2, 0, 9), gun(1000.38, 1, 9)], &slots(), &ids, &ALL);
    assert_eq!((d.totals.paired, d.totals.unpaired_ours), (2, 0));
    assert!(d.first.is_empty());
    let d = diff(&van, &[gun(1000.2, 0, 9), gun(1000.21, 1, 9)], &slots(), &ids, &ALL);
    assert_eq!((d.totals.paired, d.totals.unpaired_ours), (1, 1), "0.19 s before the boundary: not carried");
}

#[test]
fn loose_fns_pair_on_order_alone_and_one_sided_fields_are_not_compared() {
    let van = vec![rec(100.6, 0, "A.F", Some(500), Some(U), json!({ "pos": 1, "this.x": 2, "ret": true }))];
    let mut o = rec(1000.5, 0, "A.F", None, None, json!({ "pos": 1, "posRust": 7, "ret": false }));
    o.loose = true;
    let d = diff(&van, &[o], &slots(), &ids, &ALL);
    assert_eq!((d.totals.paired, d.totals.unpaired_vanilla), (1, 0));
    assert_eq!(d.first[&1].fields, ["ret"]);
}

#[test]
fn capped_and_unprobed_fns_drop_out() {
    let f = |t, seq, name: &str| rec(t, seq, name, None, Some(U), json!({ "x": seq }));
    let mut cap = f(100.55, 1, "A.Hot");
    cap.capped = true;
    let van = vec![f(100.52, 0, "A.Hot"), cap, f(100.6, 2, "A.Cold"), f(100.7, 3, "A.Unported")];
    let ours = vec![f(1000.45, 0, "A.Hot"), f(1000.5, 1, "A.Hot"), f(1000.6, 2, "A.Cold")];
    let probed: HashSet<String> = ["A.Hot", "A.Cold"].map(String::from).into();
    let d = diff(&van, &ours, &slots(), &ids, &Scope { instrumented: Some(&probed), unseen: None, frame: FRAME });
    let t = &d.totals;
    assert_eq!((t.capped, t.unprobed_vanilla, t.paired, t.unequal), (3, 1, 1, 0), "A.Cold seq 2 = 2");
    assert!(d.first.is_empty());
}

#[test]
fn unseen_entity_records_stay_unpaired_under_their_own_kind() {
    let hit = |t, seq| rec(t, seq, "BaseCombatEntity.SetJustAttacked", Some(777), None, json!({}));
    let unseen: HashSet<u64> = [777].into();
    let d = diff(&[hit(100.6, 0)], &[], &slots(), &ids, &Scope { instrumented: None, unseen: Some(&unseen), frame: FRAME });
    assert_eq!((d.totals.unseen_vanilla, d.totals.unpaired_vanilla), (1, 1));
    assert_eq!(d.first[&1].kind, UNSEEN);
}

#[test]
fn an_entity_valued_field_compares_through_the_remap() {
    assert!(same(&json!([500, "0x0"]), &json!([9, "0x0"]), &|v| ids(0, v)));
    assert!(!same(&json!(501), &json!(9), &|v| ids(0, v)));
    assert!(!same(&json!("0x3f800000"), &json!("0x3f800001"), &|v| ids(0, v)));
}

#[test]
fn a_frame_batch_cut_at_another_boundary_takes_vanillas_cut() {
    let yaw = |t, seq, ent, y: &str| rec(t, seq, "BallistaGun.ClampYaw", Some(ent), None, json!({ "parentYaw": y }));
    // Vanilla cuts x | y z w, ours x y z | w: two calls of the boundary's frame a window early.
    let van = vec![yaw(100.3, 0, 500, "0x1"), yaw(100.505, 1, 500, "0x2"), yaw(100.506, 2, 500, "0x3"), yaw(100.7, 3, 500, "0x4")];
    let run = |y: f64, z: &str| vec![yaw(1000.3, 0, 9, "0x1"), yaw(y, 1, 9, "0x2"), yaw(1000.399, 2, 9, z), yaw(1000.6, 3, 9, "0x4")];
    let d = diff(&van, &run(1000.398, "0x3"), &slots(), &ids, &ALL);
    assert_eq!((d.totals.paired, d.totals.unequal), (4, 0));
    // A real difference in the run keeps ours' cut.
    assert!(diff(&van, &run(1000.398, "0x5"), &slots(), &ids, &ALL).totals.unequal > 0);
    // So does a call more than a frame plus the stamp offset from vanilla's on the window clock.
    assert!(diff(&van, &run(1000.3, "0x3"), &slots(), &ids, &ALL).totals.unequal > 0);
}

#[test]
fn shows_floats_and_bits() {
    use crate::probe_report::show;
    assert_eq!(show(&json!("0x3f800000")), "1 (0x3f800000)");
    assert_eq!(show(&json!(["0x3f000000", "0xbf800000"])), "[0.5, -1] (0x3f000000 0xbf800000)");
    assert_eq!(show(&json!(true)), "true");
}
