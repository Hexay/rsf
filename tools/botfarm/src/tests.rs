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
