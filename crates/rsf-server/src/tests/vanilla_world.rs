//! Restored world entities against vanilla's own snapshots of the same save: vanilla staging
//! loaded out/m2's `.sav`; a headless player session (tools/tap-client-run.ps1) and the
//! RustRelay spectator of a second boot (tools/tap-run.ps1) each saw a part of it, and every
//! saved uid either saw is compared field for field with our `save` of it. Tree cells come from
//! the player session, which asks for them as the real client does.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use bevy_ecs::prelude::*;
use rsf_net::{Entities, Payload, RpcMessage, tap};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Tree, TreeList};
use rsf_proto::{Limits, Message};

use crate::Sim;
use crate::conn::auth::DevAuth;
use crate::entity::save::{SaveInfo, save};
use crate::entity::saved::{LoadReport, Restored};
use crate::entity::trees::{CLIENT_RECEIVE_TREES, TreeManager};
use crate::entity::{NetId, NetIndex};
use crate::net::ConnId;
use crate::sim::Content;
use crate::{ServerConfig, truth, world};

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

/// Differences we know and accept: (type, field path prefix, why).
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "EnvSync",
        "environment.date_time",
        "no TOD sky clock: the saved date does not advance",
    ),
    (
        "EnvSync",
        "environment.engine_time",
        "RealTimeSinceStartup includes vanilla's boot",
    ),
    (
        "DoorManipulator",
        "base_entity.flags",
        "no IO power simulation",
    ),
    (
        "ItemBasedFlowRestrictor",
        "base_entity.flags",
        "no IO power simulation",
    ),
    (
        "InvisibleVendingMachine",
        "npc_vending_machine.next_refresh",
        "TimeUntil clock: vanilla's ran since its own load",
    ),
];

fn sim() -> Sim {
    let out = Path::new(OUT);
    let map = world::map::load(&out.join("m2/proceduralmap.1000.12345.289.map"), None).unwrap();
    let truth = truth::load(&out.join("truth/25675327")).unwrap();
    let save = world::sav::load(&out.join("m2/proceduralmap.1000.12345.289.sav")).unwrap();
    let content = Content {
        truth,
        save: Some(save),
        ..Default::default()
    };
    Sim::new(
        ServerConfig::new("m2.map"),
        map,
        Box::new(DevAuth::default()),
        content,
    )
}

/// Server→client records of `out/tap/<capture>`: the player session (the non-fake connection
/// that got Approved), or with `spectator` the RustRelay fake spectator's, which subscribes to
/// every group (docs/net/TAP.md).
fn session(capture: &str, spectator: bool) -> Vec<tap::Record> {
    let path = Path::new(OUT).join("tap").join(capture).join("tap.jsonl");
    let text = std::fs::read_to_string(path).unwrap();
    let recs: Vec<_> = text.lines().filter_map(|l| tap::parse(l).ok()).collect();
    if spectator {
        return recs
            .into_iter()
            .filter(|r| r.fake && r.dir == "out")
            .collect();
    }
    let conn = recs
        .iter()
        .find(|r| r.ty == "Approved" && !r.fake)
        .expect("a player session")
        .conn;
    recs.into_iter()
        .filter(|r| r.conn == conn && r.dir == "out" && !r.fake)
        .collect()
}

/// Vanilla networks `transform.rotation.eulerAngles` of `Quaternion.Euler(saved euler)`: the
/// round trip moves the last float bits, which we do not reproduce (open: Unity's native math).
fn rot_ulp(key: &str, vanilla: &str, ours: Option<&String>) -> bool {
    let parse = |s: &str| s.trim_matches(|c| c == '"' || c == ' ').parse::<f32>().ok();
    let ours = ours.map(|o| o.trim_start_matches("Some(").trim_end_matches(')'));
    key.starts_with("base_entity.rot.")
        && matches!((parse(vanilla), ours.and_then(parse)), (Some(a), Some(b)) if {
            let d = (a - b).abs();
            d < 1e-3 || (360.0 - d).abs() < 1e-3
        })
}

/// `Debug` text → `a.b.c = leaf` for every non-`None` leaf.
fn flatten(debug: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let (mut path, mut key, mut cur) = (Vec::<String>::new(), String::new(), String::new());
    for c in debug.chars() {
        match c {
            ':' => key = std::mem::take(&mut cur).trim().to_owned(),
            '{' | '[' | '(' => {
                path.push(std::mem::take(&mut key));
                cur.clear();
            }
            ',' | '}' | ']' | ')' => {
                let v = cur.trim();
                if !key.is_empty() && !v.is_empty() && v != "None" {
                    let mut p: Vec<&str> = path
                        .iter()
                        .map(String::as_str)
                        .filter(|s| !s.is_empty())
                        .collect();
                    p.push(&key);
                    out.insert(p.join("."), v.to_owned());
                }
                key.clear();
                cur.clear();
                if c != ',' {
                    path.pop();
                }
            }
            _ => cur.push(c),
        }
    }
    out
}

fn type_of(world: &World, prefab: u32) -> String {
    world
        .resource::<truth::Prefabs>()
        .get(prefab)
        .map_or("?".into(), |p| p.type_name.clone())
}

#[test]
#[ignore = "needs out/m2 (tools/map-sav.ps1), out/tap/m2-vanilla (tools/tap-client-run.ps1), out/tap/m2-spectator (tools/tap-run.ps1 -Seed 12345 -Save …), out/truth"]
fn restored_snapshots_match_vanilla() {
    let sim = sim();
    let world = sim.world();
    let report = world.resource::<LoadReport>();
    println!(
        "spawned {:?}\ndeferred {:?}",
        report.spawned, report.deferred
    );
    for (id, &e) in &world.resource::<NetIndex>().0 {
        assert_eq!(
            world.get::<crate::entity::Networkable>(e).map(|n| n.id),
            Some(*id)
        );
    }
    let mut first: HashMap<u64, ProtoEntity> = HashMap::new();
    let mut recs = session("m2-vanilla", false);
    recs.extend(session("m2-spectator", true));
    for r in recs.iter().filter(|r| r.ty == "Entities") {
        let e = Entities::decode(&r.raw).unwrap().entity;
        let uid = e.base_networkable.as_ref().map_or(0, |b| b.uid.0);
        first.entry(uid).or_insert(e);
    }
    let (mut same, mut diff, mut absent) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    let mut rot_only = BTreeMap::new();
    let mut shown = std::collections::HashSet::new();
    for (uid, vanilla) in &first {
        let prefab = vanilla.base_networkable.as_ref().map_or(0, |b| b.prefab_id);
        let t = type_of(world, prefab);
        let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(*uid)) else {
            *absent.entry(t).or_insert(0) += 1;
            continue;
        };
        if world.get::<Restored>(e).is_none() {
            continue;
        }
        let info = SaveInfo {
            for_connection: ConnId(1),
            time: vanilla.base_entity.as_ref().map_or(0.0, |b| b.time),
            frame: u64::MAX,
        };
        let ours = save(world, e, info).unwrap();
        if ours == *vanilla {
            *same.entry(t).or_insert(0) += 1;
            continue;
        }
        let (v, o) = (
            flatten(&format!("{vanilla:?}")),
            flatten(&format!("{ours:?}")),
        );
        let mut paths: Vec<String> = v
            .iter()
            .filter(|(k, x)| o.get(*k) != Some(x) && !rot_ulp(k, x, o.get(*k)))
            .filter(|(k, _)| {
                !KNOWN
                    .iter()
                    .any(|(kt, kp, _)| *kt == t && k.starts_with(kp))
            })
            .map(|(k, x)| format!("{k}: vanilla {x} ours {:?}", o.get(k)))
            .collect();
        paths.extend(
            o.iter()
                .filter(|(k, _)| !v.contains_key(*k))
                .map(|(k, x)| format!("{k}: ours only {x}")),
        );
        if paths.is_empty() {
            *rot_only.entry(t).or_insert(0) += 1;
            continue;
        }
        if shown.insert((t.clone(), paths.len())) {
            println!("--- {t} {uid}: {paths:?}");
        }
        *diff.entry(t).or_insert(0) += 1;
    }
    println!(
        "identical {same:?}\nrotation ulps only {rot_only:?}\ndifferent {diff:?}\nnot restored {absent:?}"
    );
    assert!(diff.is_empty(), "snapshots differ: {diff:?}");
    let matched: usize = same.values().chain(rot_only.values()).sum();
    assert!(matched > 400, "{matched} compared");
}

#[test]
#[ignore = "needs out/m2, out/tap/m2-vanilla, out/truth"]
fn tree_cells_match_vanilla() {
    let sim = sim();
    let tm = sim.world().resource::<TreeManager>();
    let cells: Vec<&[u8]> = (0..100).filter_map(|i| tm.trees_in_cell(i)).collect();
    let vanilla: Vec<Vec<u8>> = session("m2-vanilla", false)
        .iter()
        .filter(|r| r.ty == "RPCMessage")
        .filter_map(|r| RpcMessage::decode(&r.raw).ok())
        .filter(|m| m.name_id == CLIENT_RECEIVE_TREES)
        .map(|m| m.args)
        .collect();
    println!(
        "vanilla sent {} tree cells; we hold {}",
        vanilla.len(),
        cells.len()
    );
    assert!(!vanilla.is_empty());
    // Known gap: vanilla's scale is DecorScale (ResourceEntity/BushEntity.InitShared: a seed of
    // position and world seed lerps the prefab's MinScale..MaxScale), not in the truth dump; ours
    // is 1. Everything else must match, in order.
    let unscaled = |mut t: Tree| {
        t.scale = 0.0;
        t
    };
    let decode = |b: &[u8]| -> Vec<Tree> {
        let list = TreeList::decode(b, Limits::NONE).unwrap();
        list.trees.into_iter().map(unscaled).collect()
    };
    let ours: Vec<Vec<Tree>> = cells.iter().map(|c| decode(c)).collect();
    let mut n = 0;
    for v in &vanilla {
        let theirs = decode(v);
        let cell = ours
            .iter()
            .find(|c| c.iter().any(|t| t.net_id == theirs[0].net_id))
            .expect("the cell of the first tree");
        let only = |a: &[Tree], b: &[Tree]| -> Vec<Tree> {
            a.iter().filter(|t| !b.contains(t)).cloned().collect()
        };
        assert_eq!(
            (only(cell, &theirs), only(&theirs, cell)),
            (vec![], vec![]),
            "(ours only, vanilla only) at tree {}",
            theirs[0].net_id.0
        );
        assert_eq!(*cell, theirs, "same trees, other order");
        n += theirs.len();
    }
    println!("{n} trees equal but for scale");
}
