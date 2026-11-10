use std::collections::HashMap;

use serde_json::json;

use crate::capture::CovLine;
use crate::coverage::{Coverage, Stats};
use crate::surface::{CONSOLE, RPC, Surface};

fn line(kind: &str, ty: Option<&str>, name: &str, id: Option<u32>, t: f64) -> CovLine {
    CovLine {
        t,
        conn: 7,
        kind: kind.into(),
        ty: ty.map(Into::into),
        name: Some(name.into()),
        id,
        ok: true,
        reject: None,
    }
}

fn surface() -> Surface {
    // Per test thread: tests run in parallel and each removes its dir.
    let t = format!("{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_digit(), "");
    let dir = std::env::temp_dir().join(format!("botfarm-test-{}-{t}", std::process::id()));
    _ = std::fs::create_dir_all(&dir);
    let p = dir.join("surface.json");
    let s = json!({"build": 1, "messages": [{"type": "Tick"}],
        "rpcs": [{"type": "StorageContainer", "name": "RPC_OpenLoot", "id": 5},
                 {"type": "WorldItem", "name": "RPC_OpenLoot", "id": 5},
                 {"type": "Door", "name": "RPC_OpenDoor", "id": 9}],
        "console": [{"name": "chat.say", "args": ["string"]}, {"name": "inventory.giveid", "admin": true}]});
    _ = std::fs::write(&p, s.to_string());
    let parent = HashMap::from([("BoxStorage".to_owned(), "StorageContainer".to_owned())]);
    let out = Surface::load(&p, parent);
    _ = std::fs::remove_dir_all(&dir);
    out.unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn rpc_lines_resolve_up_the_base_chain_or_by_a_unique_id() {
    let s = surface();
    let key = |l: &CovLine| s.resolve(l).map(|k| (k.0, k.1));
    assert_eq!(
        key(&line(
            "rpc",
            Some("BoxStorage"),
            "rpc_openloot",
            Some(5),
            0.0
        )),
        Some((RPC, "StorageContainer.RPC_OpenLoot".into()))
    );
    assert_eq!(
        key(&line("rpc", Some("Sign"), "RPC_OpenLoot", Some(5), 0.0)),
        Some((RPC, "?Sign.RPC_OpenLoot".into()))
    );
    assert_eq!(
        key(&line("rpc", None, "RPC_OpenDoor", Some(9), 0.0)),
        Some((RPC, "Door.RPC_OpenDoor".into()))
    );
    assert_eq!(
        key(&line("console", None, "chat.say", None, 0.0)),
        Some((CONSOLE, "chat.say".into()))
    );
    assert_eq!(
        key(&line("console", None, "nope.nope", None, 0.0)),
        Some((CONSOLE, "?nope.nope".into()))
    );
    assert_eq!(key(&line("kick", None, "x", None, 0.0)), None);
}

#[test]
fn coverage_merge_reports_first_acceptance_and_gaps_shrink() {
    let s = surface();
    let mut cov = Coverage::default();
    let total = cov.gaps(&s).len();
    let mut stats = Stats::new();
    let e = stats.entry((CONSOLE, "chat.say".into())).or_default();
    e.count = 1;
    e.exercised = 2;
    assert_eq!(cov.merge(&stats, "r/s1").len(), 1);
    assert!(cov.merge(&stats, "r/s2").is_empty());
    assert_eq!(cov.gaps(&s).len(), total - 1);
    assert_eq!(cov.console["chat.say"].first.as_deref(), Some("r/s1"));
}

#[test]
fn coverage_lines_match_replayed_actions_by_label_and_time() {
    let report = json!({"connections": [{"conn": 7, "userid": 1, "start": 100.0, "report": {"window": [10.0, 50.0],
        "actions": [
            {"n": 1, "label": "rpc rpc_openloot", "vanilla_t": 1.0, "missing": [], "extra": [], "unmapped": null},
            {"n": 2, "label": "rpc rpc_opendoor", "vanilla_t": 2.0, "missing": ["rpc x"], "extra": [], "unmapped": null},
            {"n": 3, "label": "ConsoleCommand", "vanilla_t": 3.0, "missing": [], "extra": [], "unmapped": null}]}}]});
    let lines = [
        line("rpc", Some("BoxStorage"), "RPC_OpenLoot", Some(5), 111.05),
        line("rpc", Some("Door"), "RPC_OpenDoor", Some(9), 112.0),
        line("console", None, "chat.say", None, 113.1),
        line("rpc", Some("Door"), "RPC_OpenDoor", Some(9), 140.0),
    ];
    assert_eq!(
        crate::replay::verify(&report, &lines),
        vec![Some(true), Some(false), Some(true), None]
    );
}

#[test]
fn vanilla_exceptions_group_by_head_and_frame_without_rcon_noise() {
    let log = "x\n\
ObjectDisposedException: Cannot access a disposed object.\n  at System.Net.Sockets.NetworkStream.EndWrite (IAsyncResult r) [0x00015] in <a>:0\n\
Facepunch.Rcon.<>c__DisplayClass27_0:<OnConnection>b__3(Exception)\n\n\
NullReferenceException: Object reference not set\nUnityEngine.Debug:LogException(Exception)\nBasePlayer:OnRpcMessage(BasePlayer, UInt32, Message)\n\n\
NullReferenceException: Object reference not set\nBasePlayer:OnRpcMessage(BasePlayer, UInt32, Message)\n";
    assert_eq!(
        crate::vlog::exceptions(log),
        ["2× NullReferenceException: Object reference not set — at BasePlayer:OnRpcMessage(BasePlayer, UInt32, Message)"]
    );
}

#[test]
fn verdicts_add_to_a_merged_scenario_without_counting_it_twice() {
    let key = (CONSOLE, "chat.say".to_owned());
    let mut played = Stats::new();
    played.entry(key.clone()).or_default().count = 1;
    let mut verdicts = Stats::new();
    verdicts.entry(key.clone()).or_default().verified = 1;
    let mut cov = Coverage::default();
    assert_eq!(cov.merge(&played, "r/s1").len(), 1);
    cov.add_verdicts(&verdicts);
    let s = cov.get(&key).unwrap_or_else(|| panic!("merged"));
    assert_eq!((cov.scenarios, s.count, s.verified), (1, 1, 1));
}

#[test]
fn overlapping_scenarios_count_their_span_not_their_phase_sum() {
    let rec = |started: f64, ended: f64| crate::scenario::Record {
        started,
        ended,
        phases: crate::throughput::Phases { play: ended - started, ..Default::default() },
        ..Default::default()
    };
    let t = crate::throughput::of(&[rec(0.0, 100.0), rec(50.0, 160.0)]);
    assert_eq!((t.wall_s, t.phases.wall()), (160.0, 210.0));
    // Records from before the spans existed fall back to the phase sum.
    assert_eq!(crate::throughput::of(&[rec(0.0, 0.0)]).wall_s, 0.0);
}

#[test]
fn the_farm_hands_out_max_scenarios_then_none() {
    let mut cfg = crate::config::parse(["--max-scenarios", "2", "--stop-file", "/nonexistent/STOP"].map(String::from).into_iter())
        .unwrap_or_else(|e| panic!("{e}"));
    cfg.vanillas = 2;
    let s = surface();
    let farm = crate::farm::Farm::new(&cfg, &s, Coverage::default(), "/nonexistent/coverage.json".into());
    let got: Vec<_> = (0..4).map(|_| farm.take_scenario()).collect();
    assert_eq!(got, vec![Some(1), Some(2), None, None]);
    assert_eq!((farm.take_vanilla(), farm.take_vanilla()), (1, 2));
}

#[test]
fn an_archived_binary_replays_with_its_own_runs_colliders() -> Result<(), String> {
    let root = std::env::temp_dir().join(format!("botfarm-arch-{}", std::process::id()));
    let io = |e: std::io::Error| e.to_string();
    for (run, commit, colliders) in [("old", "aaa", "colliders.bin"), ("new", "bbb", "colliders4.bin")] {
        std::fs::create_dir_all(root.join(run)).map_err(io)?;
        let ri = crate::archive::RunInfo {
            replay: crate::archive::Build { commit: commit.into(), ..Default::default() },
            colliders: colliders.into(),
            ..Default::default()
        };
        std::fs::write(root.join(run).join("run.json"), serde_json::to_string(&ri).map_err(|e| e.to_string())?).map_err(io)?;
    }
    let mut cfg = crate::config::parse(std::iter::empty()).unwrap_or_else(|e| panic!("{e}"));
    cfg.root = root.clone();
    let got = crate::archive::colliders_for(&cfg, std::path::Path::new("out/bin/aaa/replay"));
    let none = crate::archive::colliders_for(&cfg, std::path::Path::new("out/bin/ccc/replay"));
    _ = std::fs::remove_dir_all(&root);
    assert_eq!((got, none), (Some("colliders.bin".into()), None));
    Ok(())
}

#[test]
fn segments_chain_marks_and_saves() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("botfarm-seg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("segments.json"), "[1,2]").map_err(|e| e.to_string())?;
    let p = crate::segments::plan(7, &dir).ok_or("no plan")?;
    _ = std::fs::remove_dir_all(&dir);
    let got: Vec<_> = p.iter().map(|s| (s.from.as_str(), s.to.as_str(), s.save.as_str(), s.save_end.as_str(), s.save_mark.as_deref())).collect();
    assert_eq!(
        got,
        [
            ("start-7", "segend-7-1", "window.sav", "seg-1.sav", Some("segend-7-1")),
            ("seg-7-1", "segend-7-2", "seg-1.sav", "seg-2.sav", Some("segend-7-2")),
            ("seg-7-2", "end-7", "seg-2.sav", "window.end.sav", Some("save-end-7")),
        ]
    );
    Ok(())
}
