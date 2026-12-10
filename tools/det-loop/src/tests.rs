use serde_json::json;

use crate::board;
use crate::locate;
use crate::queue::{Finding, Status, rank};

fn finding(scenario: &str, frame: i64, f: &str, status: Status) -> Finding {
    Finding { scenario: scenario.into(), frame, fnn: f.into(), kind: "unequal".into(), site: "X.cs:1".into(), status, stepdiff: None, report: "-".into(), note: "-".into() }
}

#[test]
fn a_boot_blocked_row_targets_each_boot_time_stream_and_the_first_one_past_boot() {
    let r = json!({"det": {"frames": 481, "prefix": 0, "exact": false, "first": {"stream": "takes", "frame": -1, "what": "t"},
        "streams": [{"stream": "takes", "frame": -1, "what": "t"}, {"stream": "sends", "frame": 0, "what": "s"},
                    {"stream": "draws", "frame": 1, "what": "d"}, {"stream": "position", "frame": 32, "what": "p"}]}});
    let row = board::row("det-x", &r).unwrap_or_else(|| panic!("no row"));
    let t: Vec<(String, i64, bool)> = board::targets(&row).into_iter().map(|t| (t.stream, t.frame, t.after_boot)).collect();
    assert_eq!(t, [("takes".into(), -1, false), ("sends".into(), 0, false), ("draws".into(), 1, true)]);
    let later = board::row("det-y", &json!({"det": {"frames": 9, "prefix": 4, "exact": false, "first": {"stream": "draws", "frame": 4, "what": "d"}}}))
        .unwrap_or_else(|| panic!("no row"));
    assert_eq!(board::targets(&later), std::slice::from_ref(&later));
}

#[test]
fn a_pick_differing_only_in_net_ids_is_a_boot_shadow() {
    let pick = |fields: serde_json::Value, v: serde_json::Value, o: serde_json::Value| json!({"kind": "unequal", "fields": fields, "vanilla": v, "ours": o});
    assert!(crate::diagnose::ids_only(&pick(json!(["ent", "target"]), json!({"ent": 21746, "v": {"target": [21705, 3]}}), json!({"ent": 21720, "v": {"target": [21742, 3]}}))));
    assert!(!crate::diagnose::ids_only(&pick(json!(["ent", "amount"]), json!({"ent": 21746, "v": {"amount": 5}}), json!({"ent": 21720, "v": {"amount": 4}}))));
    assert!(!crate::diagnose::ids_only(&json!({"kind": "missing", "fields": []})));
}

#[test]
fn a_report_gives_its_board_row_and_totals() {
    let r = json!({"det": {"frames": 1001, "prefix": 40, "exact": false, "first": {"stream": "draws", "frame": 40, "what": "a\tb"}}});
    let row = board::row("det-x", &r).unwrap_or_else(|| panic!("no row"));
    assert_eq!((row.prefix, row.stream.as_str(), row.frame, row.what.as_str()), (40, "draws", 40, "a b"));
    let exact = board::row("det-y", &json!({"det": {"frames": 11, "prefix": 11, "exact": true, "first": null}})).unwrap_or_else(|| panic!("no row"));
    assert_eq!(row.boot, None);
    assert_eq!(board::totals(&[row.clone(), exact.clone()]), "1/2 exact, prefix 51/1012 frames");
    let booting = board::row("det-z", &json!({"det": {"frames": 11, "prefix": 0, "exact": false, "boot_takes": 812, "boot_div_id": 21512,
        "first": {"stream": "takes", "frame": -1, "what": "missing"}}})).unwrap_or_else(|| panic!("no row"));
    assert_eq!(booting.boot, Some((812, 21512)));
    assert!(board::line(&booting).starts_with("det-z\t11\t0\tfalse\t812\t21512\ttakes\t-1\t"));
    assert_eq!(board::totals(&[row, exact, booting]), "1/3 exact, prefix 51/1023 frames, 1 at boot (812 takes match)");
    assert!(board::row("bot", &json!({"totals": {}})).is_none());
}

#[test]
fn a_row_carries_a_prefix_per_stream_and_the_subjects() {
    let r = json!({"det": {"frames": 100, "prefix": 0, "exact": false, "first": {"stream": "takes", "frame": -1, "what": "t"},
        "streams": [{"stream": "takes", "frame": -1, "what": "t"}, {"stream": "draws", "frame": 7, "what": "d"}],
        "subject": {"ids": 3, "prefix": 40, "stream_shadow": true, "streams": [{"stream": "position", "frame": 55}, {"stream": "kills", "frame": 40}],
                    "draws_proxy": null, "sends_conn": {"stream": "sends", "frame": 60}, "state_diffs": 2},
        "draws_gap": {"top": "DoTick/BaseAIBrain.TickMovement", "top_gap": 14453, "net": 18416}}});
    let row = board::row("det-x", &r).unwrap_or_else(|| panic!("no row"));
    let cols: Vec<String> = board::line(&row).split('\t').skip(9).map(str::to_owned).collect();
    assert_eq!(cols, ["0", "100", "100", "100", "100", "7", "100", "3", "40", "true", "100", "60", "2", "18416", "DoTick/BaseAIBrain.TickMovement:14453"]);
    assert_eq!(cols.len() + 9, board::HEADER.split('\t').count());
    assert_eq!(board::totals(&[row]), "0/1 exact, prefix 0/100 frames, subject prefix 40/100 in 1");
    let unscoped = board::row("det-y", &json!({"det": {"frames": 5, "prefix": 5, "exact": true, "first": null, "subject": {"ids": 0}}})).unwrap_or_else(|| panic!("no row"));
    assert!(board::line(&unscoped).ends_with("\t-\t-\t-\t-\t-\t-\t-\t-"));
}

#[test]
fn queue_rows_dedupe_across_scenarios_and_rank_by_blocked_then_frame() {
    let found = [
        finding("det-a", 30, "A.Late", Status::NeedsVector),
        finding("det-b", 90, "B.Shared", Status::NeedsVector),
        finding("det-c", 50, "B.Shared", Status::Ready),
        finding("det-d", 10, "C.Early", Status::Ready),
    ];
    let rows = rank(&found);
    let order: Vec<(&str, usize, i64)> = rows.iter().map(|r| (r.key.0.as_str(), r.scenarios.len(), r.frame)).collect();
    assert_eq!(order, [("B.Shared", 2, 50), ("C.Early", 1, 10), ("A.Late", 1, 30)]);
    assert_eq!(rows[0].status, Status::Ready, "the row takes its readiest finding");
}

#[test]
fn a_call_is_found_again_in_a_rerun_by_frame_this_and_occurrence() {
    let dir = std::env::temp_dir().join(format!("det-loop-test-{}", std::process::id()));
    let (a, b) = (dir.join("a"), dir.join("b"));
    for d in [&a, &b] {
        std::fs::create_dir_all(d).unwrap_or_else(|e| panic!("{e}"));
    }
    let w = |p: &std::path::Path, s: &str| std::fs::write(p, s).unwrap_or_else(|e| panic!("{e}"));
    w(&a.join("det.jsonl"), "{\"loaded\":0}\n{\"start\":100}\n");
    w(&b.join("det.jsonl"), "{\"start\":200}\n");
    // wide run: two F calls on ent 7 in det frame 5; the divergence is the second
    w(&a.join("probe.jsonl"), "{\"seq\":1,\"fn\":\"T.F\",\"f\":104,\"ent\":7}\n{\"seq\":3,\"fn\":\"T.F\",\"f\":105,\"ent\":7}\n{\"seq\":4,\"fn\":\"T.G\",\"f\":105,\"ent\":7}\n{\"seq\":9,\"fn\":\"T.F\",\"f\":105,\"ent\":7}\n{\"seq\":2,\"fn\":\"T.F\",\"f\":106,\"ent\":7}\n");
    // vector re-run: other seqs, another start, `pre` on each record
    w(&b.join("probe.jsonl"), "{\"seq\":50,\"fn\":\"T.F\",\"f\":205,\"ent\":7,\"pre\":{}}\n{\"seq\":51,\"fn\":\"T.F\",\"f\":205,\"ent\":8,\"pre\":{}}\n{\"seq\":52,\"fn\":\"T.F\",\"f\":205,\"ent\":7,\"pre\":{}}\n");
    let c = locate::find(&a.join("probe.jsonl"), "T.F", 9).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c, locate::Call { frame: 5, this: Some(7), nth: 1 });
    assert_eq!(locate::seq_in(&b.join("probe.jsonl"), "T.F", &c), Ok(Some(52)));
    let _ = std::fs::remove_dir_all(&dir);
}
