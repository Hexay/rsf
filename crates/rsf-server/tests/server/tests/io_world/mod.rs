//! IO world check (T4, docs/net/PROBES.md § World check): a data/scenarios/*.txt run on ours, as
//! vanilla's log records it, at vanilla's deterministic frame clock (1/32 s), each `rsf.dumpio`
//! diffed against vanilla's in `RSF_IO_WORLD` (default out/io-world2/server.log, from
//! `tools/determinism-run.sh` with RSF_SCENARIO). Its draw census beside it fills lockstep's shared
//! stream; spawns take vanilla's net ids (the census keys the invoke jitter by them) and, when the
//! dump has them, its poses. Needs out/truth/26139947: `task io:world`.

mod check;
pub(super) mod log;
mod run;
mod sync_check;

use std::collections::BTreeMap;
use std::time::Duration;

use log::{State, blocks, executed, io_state};
use run::Run;

use super::harness::Harness;
use crate::sim::Content;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const STEP: Duration = Duration::from_nanos(31_250_000);

/// The truth, plus the map's physics when the scenario has NPC targets (traces, triggers).
fn content(npcs: bool) -> Content {
    let truth = crate::truth::load(std::path::Path::new(&format!("{OUT}/truth/26139947"))).unwrap();
    let physics = npcs.then(|| {
        let map = crate::physics::parse_map(std::path::Path::new(&format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map"))).unwrap();
        crate::physics::load(&map, Some(std::path::Path::new(&format!("{OUT}/../{}", crate::config::DEFAULT_COLLIDERS)))).unwrap()
    });
    Content { truth, physics, ..Default::default() }
}

#[test]
#[ignore = "needs out/truth/26139947 and a vanilla run's out/io-world2/server.log"]
fn electricity_end_state_matches_vanilla() {
    let log_path = std::env::var("RSF_IO_WORLD").unwrap_or_else(|_| format!("{OUT}/io-world2/server.log"));
    let log = std::fs::read_to_string(&log_path).expect("vanilla server.log");
    let want = io_state(&log);
    let want_blocks = blocks(&log);
    let turrets = log.contains("[rsf-tap] turret ");
    let npcs = log.contains("NPC 0x");
    let combat = format!("{OUT}/../{}", crate::config::DEFAULT_COMBAT);
    // the config's truth too: combat data reads layers.json from it (a relative default misses under cargo test)
    let truth = format!("{OUT}/truth/26139947");
    let mut h = Harness::with_content(|c| { c.combat = Some(combat.into()); c.truth = truth.into() }, content(npcs));
    // runtime::install_world_data's first step: bone areas and armor for the NPCs' hits
    let w = h.sim.world_mut();
    let data = crate::combat::data::from_config(w.resource::<crate::config::ServerConfig>(), w.resource::<crate::truth::StringPool>()).unwrap();
    w.insert_resource(data);
    let mut run = Run::new(h, want_blocks.clone());
    // vanilla's DetClock realtime runs 3600 s ahead of the frame clock
    run.h.sim.world_mut().insert_resource(crate::sim::RealTimeSkew(3600.0));
    let steps = executed(&log);
    assert!(!steps.is_empty(), "no scenario lines in {log_path}");
    // with the run's draw census (RSF_DET_RANDLOG + RSF_DET_INVOKES), lockstep's filled stream
    let dir = std::path::Path::new(&log_path).parent().unwrap_or(std::path::Path::new("."));
    if let Ok(draws) = crate::determinism::census::load(dir) {
        let w = run.h.sim.world_mut();
        let start = w.resource::<crate::sim::SimTime>().frame + 1;
        println!("census: {} draws", draws.len());
        w.insert_resource(crate::rand::shared::Shared::new(1, start, draws));
        if let Ok(p) = std::env::var("RSF_IO_RANDLOG") {
            crate::rand::log::install(w, Some(std::path::Path::new(&p)), 0);
        }
        // turrets' invokes and idle sweeps draw on lockstep's shared stream
        if turrets {
            w.insert_resource(crate::determinism::start::StartFrame { frame: start, dt: STEP.as_secs_f64() });
            w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
            if let Some(o) = crate::determinism::census::invoke_order(dir) {
                w.insert_resource(o);
            }
        }
    }
    run.h.sim.world_mut().insert_resource(crate::entity::sync_vars::SentLog::default());
    let mut got = State::new();
    let mut next = 0;
    // the run's length (det-done.json's `frames`)
    let frames = std::fs::read_to_string(dir.join("det-done.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()?.get("frames")?.as_u64())
        .unwrap_or(2600) as u32;
    // a step runs after its frame's systems (vanilla: ServerMgr.Update's postfix)
    for frame in 0..frames {
        run.h.advance(STEP);
        while next < steps.len() && steps[next].0 <= frame {
            let step = steps[next].1.clone();
            run.line(&step, &mut got);
            next += 1;
        }
        crate::entity::invoke_handler::apply_adds_now(run.h.sim.world_mut());
    }
    let (mut same, mut total) = (0, 0);
    let ours: BTreeMap<_, _> = got.iter().collect();
    for (tag, v) in &want {
        let g = ours.get(tag).copied();
        let ok = g == Some(v);
        total += 1;
        same += usize::from(ok);
        println!("{} {tag:8} vanilla {v:?} ours {g:?}", if ok { "  " } else { "!!" });
    }
    println!("io world check: {same}/{total} entities identical (energy, flags, charge)");
    check::blocks(&want_blocks, &run.blocks);
    sync_check::check(dir, &run.ids(), &run.h.sim.world().resource::<crate::entity::sync_vars::SentLog>().0);
    if let Some(s) = run.h.sim.world().get_resource::<crate::rand::shared::Shared>().filter(|s| !s.unmatched.is_empty()) {
        println!("draws vanilla doesn't make (frame, key; the first few): {:?}", &s.unmatched[..s.unmatched.len().min(8)]);
    }
    assert_eq!(want.len(), got.len(), "entity sets differ");
}
