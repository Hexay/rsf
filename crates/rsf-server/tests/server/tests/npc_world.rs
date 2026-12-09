//! NPC world check (docs/server/NPCS.md § Live brains): data/scenarios/npc-combat.txt on ours
//! with live brains (`rsf.npc.live`) as deterministic vanilla ran it; each `rsf.dumpnpc`
//! (`npc::brain::dump`) against vanilla's `[rsf-tap] npc` lines (`RSF_NPC_WORLD`, default
//! out/vectors/npcw1/server.log). NPCs pair by type and creation order. Per dump and NPC: state
//! and container exact, position within 1 m, health bits, whether it has a target. Prints the
//! tallies; asserts only that both sides dumped the same NPCs (the brain host is young).
//! `task npc:world`.

use std::collections::BTreeMap;

use crate::npc::brain::dump::NpcDumps;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

/// One dump: label (`Type#n`) → fields after the type.
type Dump = BTreeMap<String, Vec<String>>;

fn f(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap_or(0))
}

/// Net id → `Type#n` by first sight, per side.
#[derive(Default)]
struct Labels(BTreeMap<u64, String>, BTreeMap<String, usize>);

impl Labels {
    fn relabel<'a>(&mut self, lines: impl Iterator<Item = &'a str>) -> Dump {
        let mut d = Dump::new();
        for l in lines {
            let mut a = l.split_whitespace();
            let (Some(id), Some(ty)) = (a.next().and_then(|i| i.parse::<u64>().ok()), a.next()) else { continue };
            let label = self.0.entry(id).or_insert_with(|| {
                let n = self.1.entry(ty.to_owned()).or_default();
                *n += 1;
                format!("{ty}#{n}")
            });
            d.insert(label.clone(), a.map(str::to_owned).collect());
        }
        d
    }
}

fn vanilla_dumps(log: &str) -> Vec<Vec<String>> {
    let (mut out, mut cur) = (Vec::new(), Vec::new());
    for l in log.lines() {
        if l.contains("[rsf-tap] scenario f") && l.contains(": rsf.dumpnpc") {
            out.push(std::mem::take(&mut cur));
        } else if let Some((_, r)) = l.split_once("[rsf-tap] npc ") {
            cur.push(r.to_owned());
        }
    }
    out
}

#[derive(Default, Debug)]
struct Tally {
    npcs: usize,
    state: usize,
    container: usize,
    pos_1m: usize,
    health: usize,
    target: usize,
}

fn compare(i: usize, want: &Dump, got: &Dump, t: &mut Tally) {
    for (label, v) in want {
        t.npcs += 1;
        let Some(g) = got.get(label) else {
            println!("!! dump {i} {label}: only vanilla {}", v.join(" "));
            continue;
        };
        let cm = (0..3).map(|k| ((f(&v[k]) - f(&g[k])) * 100.0).abs()).fold(0.0f32, f32::max);
        let same = [v[3] == g[3], v[4] == g[4], cm < 100.0, v[5] == g[5], (v[6] == "0") == (g[6] == "0")];
        for (n, ok) in [&mut t.state, &mut t.container, &mut t.pos_1m, &mut t.health, &mut t.target].into_iter().zip(same) {
            *n += usize::from(ok);
        }
        if same.contains(&false) {
            println!("   dump {i} {label}: state {}/{} container {}/{} pos {cm:.0} cm health {:.1}/{:.1} target {}/{}", v[3], g[3], v[4], g[4], f(&v[5]), f(&g[5]), v[6], g[6]);
        }
    }
    for label in got.keys().filter(|l| !want.contains_key(*l)) {
        println!("!! dump {i} {label}: only ours");
    }
}

/// The deep-sea RHIBs' hull poses as `rsf.pose` steps: vanilla's buoyancy + PhysX motion is
/// unseedable (VEHICLES.md § Not ported), so each frame's `AIDriverUpdateLoop … @x,y,z` (det-invokes)
/// pins the root; yaw is the heading over ±`HALF` frames, kept while the hull barely moves.
/// `RSF_NPC_BOAT_PINS=0` runs without (the unpinned score).
fn boat_pins(dir: &std::path::Path) -> Vec<(u32, String)> {
    const HALF: usize = 8;
    if std::env::var("RSF_NPC_BOAT_PINS").is_ok_and(|v| v == "0") {
        return Vec::new();
    }
    let text = std::fs::read_to_string(dir.join("det-invokes.txt")).unwrap_or_default();
    let mut tracks: BTreeMap<u64, Vec<(u32, [u32; 3])>> = BTreeMap::new();
    for l in text.lines().filter(|l| l.contains(" BaseVehicle.AIDriverUpdateLoop RHIB ")) {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (Some(frame), Some(id), Some((_, at))) = (w[0].parse().ok(), w.get(6).and_then(|s| s.parse().ok()), l.rsplit_once('@')) else { continue };
        let b: Vec<u32> = at.split(',').filter_map(|h| u32::from_str_radix(h, 16).ok()).collect();
        if let [x, y, z] = b[..] {
            tracks.entry(id).or_default().push((frame, [x, y, z]));
        }
    }
    let mut steps = Vec::new();
    for t in tracks.into_values() {
        let mut yaw: Option<f32> = None;
        for (i, &(frame, p)) in t.iter().enumerate() {
            let (a, b) = (t[i.saturating_sub(HALF)].1, t[(i + HALF).min(t.len() - 1)].1);
            let (dx, dz) = (f32::from_bits(b[0]) - f32::from_bits(a[0]), f32::from_bits(b[2]) - f32::from_bits(a[2]));
            if dx.hypot(dz) > 0.2 {
                yaw = Some(dx.atan2(dz).to_degrees());
            }
            let y = yaw.map_or(String::new(), |y| format!(" {}", y.to_bits()));
            steps.push((frame, format!("rsf.pose rhib.deepsea.prefab~ {} {} {}{y}", p[0], p[1], p[2])));
        }
    }
    steps
}

/// The idle vehicles' spawn settle (rowboat, bike: unpinned rigid bodies) as `rsf.pose` steps
/// from their `CheckNavmeshSettled @x,y,z` runs F1..Fn (32 fps, 1 s = 32 frames): the move that
/// started the invoke at F1 − 32, and the last move over 1 m at Fn − 32 (npc::navbuild::settle).
fn settle_pins(dir: &std::path::Path) -> Vec<(u32, String)> {
    let text = std::fs::read_to_string(dir.join("det-invokes.txt")).unwrap_or_default();
    let mut runs: BTreeMap<u64, (String, Vec<(u32, String)>)> = BTreeMap::new();
    for l in text.lines().filter(|l| l.contains(" BaseVehicle.CheckNavmeshSettled ") && !l.contains(" RHIB ")) {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (Some(frame), Some(id), Some((path, at))) = (w[0].parse().ok(), w.get(6).and_then(|s| s.parse().ok()), l.rsplit_once('@')) else { continue };
        let Some(file) = path.rsplit('/').next() else { continue };
        let pos: Vec<String> = at.split(',').filter_map(|h| u32::from_str_radix(h, 16).ok()).map(|b| b.to_string()).collect();
        let e = runs.entry(id).or_insert_with(|| (file.to_owned(), Vec::new()));
        e.1.push((frame, pos.join(" ")));
    }
    let mut steps = Vec::new();
    for (file, r) in runs.into_values() {
        let (first, last) = (&r[0], &r[r.len() - 1]);
        steps.push((first.0.saturating_sub(32), format!("rsf.pose {file}~ {}", first.1)));
        if r.len() > 1 {
            steps.push((last.0.saturating_sub(32), format!("rsf.pose {file}~ {}", last.1)));
        }
    }
    steps
}

/// The restored modular cars' boot settle (a chassis tips and slides onto its rest: unseedable
/// rigid-body motion): det-end.sav's pose (position + rotation) at the last frame a
/// `NetworkPositionTick @x,y,z` (det-invokes) showed the car moving.
fn rest_pins(dir: &std::path::Path) -> Vec<(u32, String)> {
    let text = std::fs::read_to_string(dir.join("det-invokes.txt")).unwrap_or_default();
    let mut last: BTreeMap<u64, (u32, String, String)> = BTreeMap::new();
    for l in text.lines().filter(|l| l.contains(" BaseEntity.NetworkPositionTick ModularCar ")) {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (Some(frame), Some(id), Some((path, at))) = (w[0].parse().ok(), w.get(6).and_then(|s| s.parse().ok()), l.rsplit_once('@')) else { continue };
        let Some(file) = path.rsplit('/').next() else { continue };
        match last.get_mut(&id) {
            Some(s) if s.2 != at => *s = (frame, file.to_owned(), at.to_owned()),
            Some(_) => {}
            None => {
                last.insert(id, (0, file.to_owned(), at.to_owned()));
            }
        }
    }
    let Ok(end) = crate::world::sav::load(&dir.join("det-end.sav")) else { return Vec::new() };
    let bits = |v: &rsf_proto::generated::unityengine::Vector3| format!("{} {} {}", v.x.to_bits(), v.y.to_bits(), v.z.to_bits());
    let mut steps = Vec::new();
    for e in &end.entities {
        let (Some(n), Some(b)) = (e.base_networkable.as_ref(), e.base_entity.as_deref()) else { continue };
        if let Some((frame, file, _)) = last.get(&n.uid.0).filter(|s| s.0 > 0) {
            steps.push((*frame, format!("rsf.pose {file}~ {} {}", bits(&b.pos), bits(&b.rot))));
        }
    }
    steps
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map + navmesh, the install and a vanilla npc-combat run"]
fn npc_combat_matches_vanilla() {
    let log_path = std::env::var("RSF_NPC_WORLD").unwrap_or_else(|_| format!("{OUT}/vectors/npcw1/server.log"));
    let log = std::fs::read_to_string(&log_path).expect("vanilla server.log");
    let npcs = std::env::var("RSF_NPC_TRUTH").unwrap_or_else(|_| format!("{OUT}/truth/26139947/npcs.json"));
    let install = std::env::var("RSF_INSTALL").unwrap_or_else(|_| "/srv/agents/work/rust-builds/26139947".into());
    let want = vanilla_dumps(&log);
    let mut by_type: std::collections::HashMap<String, Vec<u64>> = Default::default();
    for l in want.iter().flatten() {
        let mut a = l.split_whitespace();
        if let (Some(id), Some(ty)) = (a.next().and_then(|i| i.parse().ok()), a.next()) {
            let ids = by_type.entry(ty.to_owned()).or_default();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    let dir = std::path::Path::new(&log_path).parent().unwrap();
    let cfg = |c: &mut crate::config::ServerConfig| {
        c.ai.npc_live = true;
        c.ai.npcs = Some(npcs.into());
        // SpawnHandler's animals (f2014 on) get live brains
        c.ai.prefabs = Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/prefabs-26139947.jsonl").into());
        // a staged truth dump (doornav/modvol.<size>.<seed>.json) before it replaces out/truth
        if let Ok(t) = std::env::var("RSF_WORLD_TRUTH") {
            c.truth = t.into();
        }
        // a staged bake (its .bv4/.trig/pruner beside it) before it replaces out/physics
        if let Ok(p) = std::env::var("RSF_WORLD_COLLIDERS") {
            c.colliders = Some(p.into());
        }
        c.ai.rustnative = Some(format!("{install}/RustDedicated_Data/Plugins/libRustNative.so").into());
        // vanilla's own det-start navmesh + its runtime tile changes (a bit-identical npc-combat rerun
        // with RSF_TAP_NAV=1), else the map's cache, whose tunnel tiles lack the boot rebuilds
        let navdir = std::path::PathBuf::from(std::env::var("RSF_NPC_NAV").unwrap_or_else(|_| format!("{OUT}/vectors/npcw7")));
        let (start, tiles) = (navdir.join("start.navmesh"), navdir.join("navtiles.jsonl"));
        let own = start.exists() && tiles.exists();
        c.ai.navmesh = Some(if own { start } else { format!("{OUT}/nav/proceduralmap.1000.12345.289.navmesh").into() });
        c.ai.navtiles = own.then_some(tiles);
        // ours builds the runtime tiles; the record checks them (RSF_NPC_NAVREPLAY=1 lands it instead)
        c.ai.navtiles_replay = std::env::var("RSF_NPC_NAVREPLAY").is_ok_and(|v| v == "1");
        // npcw7's boot rebuilds park behind the start save and land at det frame 32
        c.ai.navtiles_gate = Some(32);
        // tools/tap DetMode builds every rebuild synchronously
        c.ai.navtiles_sync = true;
        // the tile builder re-reads the map's terrain and placements
        c.map = format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map").into();
        c.ai.npc_designs = Some(format!("{install}/cfg/ai").into());
        // ours' draw log beside vanilla's det-rand.jsonl (`replay randdiff`)
        c.determ.randlog = std::env::var("RSF_NPC_RANDLOG").ok().map(Into::into);
        // the animal brains' state changes and poses (brain/trace.rs)
        c.ai.trace = std::env::var("RSF_NPC_AITRACE").ok().map(Into::into);
    };
    // the save's spawn groups (tunnel/underwater dwellers, dungeon scarecrows): their start-list
    // SpawnInitial and SpawnHandler's group tick, as determinism::start::install
    let mut pins = boat_pins(dir);
    pins.extend(settle_pins(dir));
    pins.extend(rest_pins(dir));
    let install = |w: &mut bevy_ecs::world::World| {
        w.resource_mut::<crate::scenario::Scenario>().add_steps(pins);
        w.insert_resource(NpcDumps::default());
        w.insert_resource(crate::npc::sci2::Sci2Poses::default());
        w.insert_resource(crate::npc::poses::TickPoses::default());
        w.insert_resource(crate::determinism::census_pairs::NpcPairs::new(by_type));
        crate::determinism::start::install_start_invokes(w);
        crate::spawn_group::tick::install(w);
        crate::determinism::start::pin_start_uid(w, dir);
        // vanilla's 60 s SpawnTick (f1920 on): dive sites and junk piles request tile rebuilds
        super::event_world_cases::populations(w);
    };
    // to vanilla's capture end (det-done.json `frames`), past the last dump
    let end = std::fs::read_to_string(dir.join("det-done.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()?.get("frames")?.as_u64()).unwrap_or(0);
    let mut h = super::event_world::run_scenario_until(&log, dir, cfg, install, end as u32);
    let ours = h.sim.world_mut().remove_resource::<NpcDumps>().unwrap().0;
    let sci2 = h.sim.world_mut().remove_resource::<crate::npc::sci2::Sci2Poses>().unwrap_or_default();
    let s = super::npc_world_sci2::report(dir, &sci2);
    if let Some(t) = h.sim.world_mut().remove_resource::<crate::npc::poses::TickPoses>() {
        super::npc_world_sci2::report_gen1(dir, &t);
    }
    assert!(s.rows > 0, "no vanilla scientist2 poses in det-invokes.txt");
    if let Some(c) = h.sim.world().get_resource::<crate::npc::navbuild::queue::TileBuilder>().and_then(|b| b.check.as_ref()) {
        println!("{}", c.summary());
    }
    if let Some(c) = h.sim.world().get_resource::<crate::npc::navbuild::doorflags::DoorGates>().and_then(|g| g.check.as_ref()) {
        println!("{}", c.summary());
    }
    let (mut lv, mut lo, mut t) = (Labels::default(), Labels::default(), Tally::default());
    for (i, (v, o)) in want.iter().zip(&ours).enumerate() {
        let (v, o) = (lv.relabel(v.iter().map(String::as_str)), lo.relabel(o.iter().map(String::as_str)));
        compare(i, &v, &o, &mut t);
    }
    println!("npc world check over {} dumps: {t:?}", want.len());
    super::event_world::print_unmatched(&h);
    assert_eq!(want.len(), ours.len(), "dump counts differ");
}
