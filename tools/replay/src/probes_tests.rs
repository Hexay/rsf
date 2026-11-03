use serde_json::json;

use super::*;

fn rec(t: f64, seq: u64, f: &str, ent: Option<u64>, user: Option<u64>, v: Value) -> Rec {
    let Value::Object(v) = v else { panic!("v: {v}") };
    let v = v.into_iter().collect();
    Rec { t, seq, f: f.into(), ent, user, v }
}

const U: u64 = 76_561_190_000_000_000;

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
    let d = diff(&van, &ours, &slots(), &ids);
    assert_eq!((d.totals.paired, d.totals.unequal, d.totals.unpaired_vanilla, d.totals.unpaired_ours), (4, 1, 0, 0));
    assert!(!d.first.contains_key(&0));
    let u = &d.first[&1];
    assert_eq!((u.field.as_str(), u.seq), ("deployPos", (3, 13)));
    assert_eq!(u.fields, ["deployPos", "ret"], "inputs before ret");
    assert_eq!((u.vanilla.clone(), u.ours.clone()), (json!(["0x40000000", "0x0"]), json!(["0x40000001", "0x0"])));
}

#[test]
fn user_less_records_go_to_the_latest_window_and_count_unpaired_and_outside() {
    let aim = |t, seq, ent, user| rec(t, seq, "BallistaGun.RotateBallista", Some(ent), user, json!({ "dt": "0x3c75c28f" }));
    let van = vec![aim(100.6, 0, 500, None), aim(100.7, 1, 500, None), aim(99.0, 2, 500, None), aim(100.8, 3, 500, Some(U + 1))];
    let ours = vec![aim(1000.5, 0, 9, None)];
    let d = diff(&van, &ours, &slots(), &ids);
    let t = &d.totals;
    assert_eq!((t.paired, t.unequal, t.unpaired_vanilla, t.unpaired_ours), (1, 0, 1, 0));
    assert_eq!((t.outside_vanilla, t.outside_ours), (2, 0), "before the first window; another player's");
}

#[test]
fn an_entity_valued_field_compares_through_the_remap() {
    assert!(same(&json!([500, "0x0"]), &json!([9, "0x0"]), &|v| ids(0, v)));
    assert!(!same(&json!(501), &json!(9), &|v| ids(0, v)));
    assert!(!same(&json!("0x3f800000"), &json!("0x3f800001"), &|v| ids(0, v)));
}

#[test]
fn shows_floats_and_bits() {
    use crate::probe_report::show;
    assert_eq!(show(&json!("0x3f800000")), "1 (0x3f800000)");
    assert_eq!(show(&json!(["0x3f000000", "0xbf800000"])), "[0.5, -1] (0x3f000000 0xbf800000)");
    assert_eq!(show(&json!(true)), "true");
}
