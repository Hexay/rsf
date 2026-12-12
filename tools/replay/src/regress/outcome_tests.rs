use super::*;

fn out(differ: u64, causes: &[&str]) -> Outcome {
    Outcome { actions: 10, differ, causes: causes.iter().map(|s| (*s).to_owned()).collect(), ..Outcome::default() }
}

#[test]
fn ratchet_only_tightens_and_remembers_fixed_causes() {
    let e = baseline(&out(3, &["a @ -: x", "b @ -: y"]));
    let better = out(2, &["b @ -: y"]);
    assert!(judge(&e, &better).0.is_empty());
    let t = tighten(&e, &better);
    assert_eq!((t.max_differ, t.absent.clone()), (2, vec!["a @ -: x".to_owned()]));
    assert_eq!(tighten(&t, &out(5, &[])).max_differ, 2);
    let (worse, _) = judge(&t, &out(3, &["a @ -: x"]));
    assert_eq!(worse, ["differ 3>2", "cause back: a @ -: x"]);
}

#[test]
fn a_det_entry_gates_only_on_its_prefix_shrinking() {
    let det = |prefix: u64, state: u64, causes: &[&str]| Outcome { det_prefix: Some(prefix), state_diffs: Some(state), ..out(0, causes) };
    let mut e = baseline(&det(40, 100, &["det @ draws: x"]));
    e.absent.push("det @ spawns: y".into());
    // the next divergence surfaced: more state diffs, an old cause back, prefix up: not worse
    let (worse, better) = judge(&e, &det(55, 300, &["det @ spawns: y"]));
    assert!(worse.is_empty(), "{worse:?}");
    assert_eq!(better, ["prefix 55>40"]);
    assert_eq!(judge(&e, &det(39, 10, &[])).0, ["prefix 39<40"]);
}

#[test]
fn accept_resets_to_now_and_logs_what_it_let_through() {
    let mut e = baseline(&out(3, &["a @ -: x"]));
    e.absent.push("b @ -: y".into());
    let now = out(4, &["b @ -: y"]);
    let (worse, _) = judge(&e, &now);
    let t = accept(&e, &now, "crates pair more actions", &worse);
    assert!(judge(&t, &now).0.is_empty());
    assert_eq!((t.max_differ, t.absent.clone()), (4, vec!["a @ -: x".to_owned()]));
    assert_eq!(t.accepted, ["crates pair more actions — let through: differ 4>3; cause back: b @ -: y"]);
}

#[test]
fn state_ceiling_is_unchecked_until_measured_then_ratchets() {
    let old = baseline(&out(3, &[]));
    assert_eq!(old.max_state_diffs, None);
    let measured = Outcome { state_diffs: Some(9), ..out(3, &[]) };
    assert!(judge(&old, &measured).0.is_empty(), "an old pin keeps passing");
    let t = tighten(&old, &measured);
    assert_eq!(t.max_state_diffs, Some(9));
    assert_eq!(tighten(&t, &Outcome { state_diffs: Some(12), ..out(3, &[]) }).max_state_diffs, Some(9));
    assert_eq!(judge(&t, &Outcome { state_diffs: Some(10), ..out(3, &[]) }).0, ["state≠ 10>9"]);
    assert_eq!(judge(&t, &out(3, &[])).0.len(), 1, "a pinned ceiling needs the measurement");
    let r = serde_json::json!({"totals": {}, "state": {"totals": {"differences": 4}}});
    assert_eq!(from_report(&r).state_diffs, Some(4));
}

#[test]
fn report_numbers_and_cause_keys() {
    let r = serde_json::json!({
        "totals": {"actions": 7, "differ": 2, "unmapped": 1, "kicked": 0},
        "probes": {"totals": {"unequal": 4}},
        "causes": [{"kind": "rpc fire missing rpc x", "target": "mortar.entity", "reason": "-", "count": 2}],
    });
    let o = from_report(&r);
    assert_eq!((o.actions, o.differ, o.unmapped, o.unequal_probes), (7, 2, 1, 4));
    assert_eq!(o.causes, ["rpc fire missing rpc x @ mortar.entity: -"]);
}

#[test]
fn payload_is_report_only_until_pinned_then_ratchets_and_a_rise_is_worse() {
    let pay = |n: u64| Outcome { payload_diffs: Some(n), ..out(3, &[]) };
    let old = baseline(&pay(5));
    assert_eq!(old.max_payload_diffs, None, "no seeding without RSF_PAYLOAD_SEED=1");
    assert_eq!(judge(&old, &pay(5)), (Vec::new(), Vec::new()));
    assert_eq!(tighten(&old, &pay(5)).max_payload_diffs, None);
    assert_eq!(accept(&old, &pay(5), "r", &[]).max_payload_diffs, None);
    let t = Expect { max_payload_diffs: Some(5), ..old };
    assert_eq!(tighten(&t, &pay(4)).max_payload_diffs, Some(4));
    assert_eq!(judge(&t, &pay(6)).0, ["payload≠ 6>5"]);
    assert_eq!(accept(&t, &pay(6), "r", &[]).max_payload_diffs, Some(6));
    assert_eq!(from_report(&serde_json::json!({"totals": {"payload": 2}})).payload_diffs, Some(2));
    assert!(summary(&pay(2)).contains(", 2 payload≠"));
}
