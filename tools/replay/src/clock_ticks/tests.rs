use super::*;

fn value(recs: &[Rec], origin: f64) -> Value {
    serde_json::to_value(clock_ticks(recs, origin)).unwrap_or_default()
}

fn rec(t: f64, clock: &str, ent: Option<u64>, ids: Vec<u64>, dt: Option<u32>) -> Rec {
    Rec { t, tt: Some(1), clock: clock.into(), ent, ids, dt, ..Default::default() }
}

#[test]
fn sends_join_their_turret_and_batches_split_per_id_on_the_pins_clock() {
    let mut needs = rec(11.0, "needs", None, vec![9, 12], Some(2));
    needs.flags = vec![1, 10];
    let recs = [rec(10.5, "turret", Some(7), vec![], Some(1)), rec(10.6, "turret_send", Some(7), vec![], None), needs];
    let v = value(&recs, 10.0);
    assert_eq!(v["turret"]["7"].as_array().map(Vec::len), Some(2));
    assert_eq!(v["turret"]["7"][1]["dt"], Value::Null);
    assert_eq!(v["needs"]["12"][0], json!({"t": 1.0, "tt": 1, "dt": 2, "flags": 10}));
    assert_eq!(v["recorded"], json!(true));
    let horse = Rec { max: Some(5), unsaved: Some([1, 2, 3]), ..rec(12.0, "horse_decay", Some(3), vec![], None) };
    assert_eq!(value(&[horse], 10.0)["horse_decay"]["3"][0], json!({"t": 2.0, "tt": 1, "max": 5, "unsaved": [1, 2, 3]}));
    let rel = Rec { user: Some(76), rt: Some(9), ..rec(13.0, "relations", None, vec![], Some(4)) };
    assert_eq!(value(&[rel], 10.0)["relations"]["76"][0], json!({"t": 3.0, "tt": 1, "dt": 4, "rt": 9}));
    let frames = |dts: Vec<u32>| Rec { dts, ..rec(14.0, "frames", None, vec![], None) };
    let save = Rec { rt: Some(8), ..rec(15.0, "save_rt", Some(5), vec![], None) };
    let v = value(&[frames(vec![1, 2]), save.clone(), frames(vec![3]), save], 10.0);
    assert_eq!(v["frames"], json!([1, 2, 3]));
    assert_eq!(v["frame_runs"], json!([[0, 1], [2, 1]]));
    assert_eq!(v["save_rt"]["5"][1], json!({"t": 5.0, "tt": 1, "rt": 8, "fi": 3}));
    let state = Rec { pos: Some([1, 2, 3]), rot: Some([4, 5, 6]), state: Some("Graze".into()), ..rec(14.0, "herd_state", Some(5), vec![], None) };
    assert_eq!(value(&[state], 10.0)["herd_state"]["5"][0], json!({"t": 4.0, "tt": 1, "pos": [1, 2, 3], "rot": [4, 5, 6], "state": "Graze"}));
    let flag = Rec { bit: Some(0x10000), on: Some(true), ..rec(15.0, "herd_flag", Some(5), vec![], None) };
    assert_eq!(value(&[flag], 10.0)["herd_flag"]["5"][0], json!({"t": 5.0, "tt": 1, "bit": 65536, "on": true}));
    let old = Rec { tt: None, ..recs[0].clone() };
    assert_eq!(value(&[old], 0.0)["recorded"], json!(false));
}

#[test]
fn a_start_marks_pre_roll_goes_before_the_slices_frames_and_moves_their_indices() {
    let run = |clock: &str, f: i64, tt: u32, dts: Vec<u32>| Rec { f: Some(f), tt: Some(tt), dts, ..rec(14.0, clock, None, vec![], None) };
    let save = Rec { rt: Some(8), ..rec(15.0, "save_rt", Some(5), vec![], None) };
    // the slice's run (frames 10..) is also the ring's last; the older ones reach frame 10
    let recs = [run("frames", 10, 7, vec![5, 6]), save, run("frames_pre", 2, 3, vec![1, 2]), run("frames_pre", 8, 4, vec![3, 4, 5]), run("frames_pre", 10, 7, vec![5, 6])];
    let v = value(&recs, 10.0);
    assert_eq!(v["frames"], json!([1, 2, 3, 4, 5, 6]));
    assert_eq!(v["frame_runs"], json!([[0, 3], [2, 4], [4, 7]]));
    assert_eq!(v["frames_pre"], json!(4));
    assert_eq!(v["save_rt"]["5"][0]["fi"], json!(6));
    assert!(v.get("frames_pre").is_some() && value(&recs[..2], 10.0).get("frames_pre").is_none());
}

#[test]
fn only_the_start_marks_rewrite_of_an_entry_is_flagged_start_with_its_pose() {
    let rewrite = |x: u32| Rec { mark_pos: Some([x, 0, 0]), mark_rot: Some([0, 1, 0]), state: Some("Idle".into()), ..rec(5.0, "gen2_state", Some(9), vec![], None) };
    let label = |t: f64| Rec { label: Some("m".into()), tt: None, ..rec(t, "livestock_cond", Some(1), vec![], None) };
    // an earlier mark's, the start mark's (at 10), the end mark's: each before its labelled rows
    let recs = [rewrite(1), label(8.0), rewrite(2), label(10.0), rewrite(3), label(70.0)];
    let v = value(&recs, 10.0);
    let rows = v["gen2_state"]["9"].as_array().cloned().unwrap_or_default();
    let starts: Vec<_> = rows.iter().filter(|r| r["start"] == json!(true)).collect();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0]["mark_pos"], json!([2, 0, 0]));
    assert_eq!(rows[2]["mark_pos"], json!([3, 0, 0]));
}

#[test]
fn seen_writes_join_their_run_and_save_reads_keep_their_order() {
    let rel = Rec { user: Some(76), rt: Some(9), ..rec(13.0, "relations", None, vec![], Some(4)) };
    let seen = Rec { user: Some(76), pairs: vec![[77, 10]], ..rec(13.0, "seen", None, vec![], None) };
    let v = value(&[rel, seen], 10.0);
    assert_eq!(v["relations"]["76"][0]["pairs"], json!([[77, 10]]));
    assert_eq!(v["relations"]["76"][0]["seen"], json!(true));
    assert_eq!(v["seen"], Value::Null);
    let reads = Rec { rts: vec![3, 4], ..rec(14.0, "save_seen", Some(5), vec![], None) };
    let until = Rec { until: Some(6), rt: Some(7), ..rec(14.0, "until", Some(8), vec![], None) };
    let set = Rec { user: Some(76), other: Some(77), rt: Some(2), ..rec(15.0, "set_seen", None, vec![], None) };
    let v = value(&[reads, until, set], 10.0);
    assert_eq!(v["save_seen"]["5"][0]["rts"], json!([3, 4]));
    assert_eq!(v["until"]["8"][0], json!({"t": 4.0, "tt": 1, "until": 6, "rt": 7}));
    assert_eq!(v["set_seen"]["76"][0]["other"], json!(77));
}
