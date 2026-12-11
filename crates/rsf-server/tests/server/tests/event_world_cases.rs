//! The events world checks (`event_world::world_check`), one per captured scenario; each run's
//! default capture under out/, overridden by its env var. `task events:world`.

use super::event_world::{OUT, world_check, world_check_cfg};

/// Live NPC brains and navigation over the m2 navmesh and the install's libRustNative
/// (`RSF_INSTALL`).
fn live_npcs(c: &mut crate::config::ServerConfig) {
    let install = std::env::var("RSF_INSTALL").unwrap_or_else(|_| "/srv/agents/work/rust-builds/26139947".into());
    c.ai.npc_live = true;
    c.ai.rustnative = Some(format!("{install}/RustDedicated_Data/Plugins/libRustNative.so").into());
    c.ai.navmesh = Some(format!("{OUT}/nav/proceduralmap.1000.12345.289.navmesh").into());
    c.ai.npc_designs = Some(format!("{install}/cfg/ai").into());
}

/// `RSF_TEST_PHYSX=1` (with the physx feature) runs the PhysX branches; a runtime opt-in because the
/// gate's tests build with replay's physx feature (tools/replay/Cargo.toml).
fn physx_on() -> bool {
    cfg!(feature = "physx") && std::env::var_os("RSF_TEST_PHYSX").is_some_and(|v| v == "1")
}

fn check(var: &str, default: &str) {
    world_check(&std::env::var(var).unwrap_or_else(|_| format!("{OUT}/{default}")));
}

/// Run with the world's `RSF_WORLD_M2/TRUTH/COLLIDERS/PLACEMENT` (research/events-handover.md
/// § World 3500/12345).
#[test]
#[ignore = "needs the 3500/12345 world (out/w3500-12345) and a vanilla launch-site run"]
fn launch_site_matches_vanilla() {
    check_start_list("RSF_LAUNCH_SITE", "ev37/launch2/server.log");
}

/// The world's `RSF_WORLD_*` as [`launch_site_matches_vanilla`] (data/scenarios/excavator.txt).
#[test]
#[ignore = "needs the 3500/12345 world (out/w3500-12345) and a vanilla excavator run"]
fn excavator_matches_vanilla() {
    check_start_list("RSF_EXCAVATOR", "ev37/exc1/server.log");
}

/// [`check`] with the whole start list (the generators' f128 `ForcePuzzleReset`, the puzzles'
/// `ResetTick`) and radiation.json's zone templates (runtime's load).
fn check_start_list(var: &str, default: &str) {
    let log = std::env::var(var).unwrap_or_else(|_| format!("{OUT}/{default}"));
    world_check_cfg(&log, |_| {}, |w| {
        crate::metabolism::radiation::load(w);
        crate::determinism::start::install_start_invokes(w);
    });
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map + colliders and a vanilla airdrop run"]
fn airdrop_matches_vanilla() {
    check("RSF_EV_WORLD", "vectors/airdrop/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli run"]
fn patrolheli_matches_vanilla() {
    // with physx_on() the wreck's gibs are PhysX bodies (RSF_PX_WORLDMODELS: a staged bake)
    let log = std::env::var("RSF_HELI_WORLD").unwrap_or_else(|_| format!("{OUT}/ev21/heli-main/server.log"));
    let physx = |c: &mut crate::config::ServerConfig| {
        c.physx = physx_on();
        // worldmodels.bin sits beside the colliders; the test runs in the crate directory
        c.colliders = Some(format!("{OUT}/../{}", crate::config::DEFAULT_COLLIDERS).into());
        c.map = format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map").into();
    };
    // the dive sites the heli's seabed sweeps hit come from the real population (~5 min);
    // RSF_EVENT_DIVE_PINS=1 places vanilla's as colliders instead (populate::collider_pins)
    let pins = std::env::var("RSF_EVENT_DIVE_PINS").is_ok_and(|v| v == "1");
    world_check_cfg(&log, physx, |w| if !pins { populations(w) });
}

/// The spawn populations over the booted save (`SpawnHandler`, as `runtime::preload` loads them),
/// in place of a capture's collider pins (npc_world's too).
pub(super) fn populations(w: &mut bevy_ecs::world::World) {
    w.remove_resource::<crate::populate::collider_pins::ColliderPins>();
    let truth = w.resource::<crate::config::ServerConfig>().truth.clone();
    let read = |f: &str| std::fs::read_to_string(truth.join(f)).unwrap();
    let mut defs = crate::truth::spawns::SpawnPopulations::from_json(&read("spawns.json")).unwrap();
    defs.checks = std::sync::Arc::new(crate::truth::spawn_checks::SpawnChecks::from_json(&read("spawnchecks.json")).unwrap());
    let layers = w.resource::<crate::world::layers::TerrainLayers>().clone();
    crate::populate::init(w, defs, layers);
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-guns run"]
fn patrolheli_guns_matches_vanilla() {
    check("RSF_HELI_GUNS", "heli/guns1/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-strafe run"]
fn patrolheli_strafe_matches_vanilla() {
    check("RSF_HELI_STRAFE", "heli/strafe3/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-flee run"]
fn patrolheli_flee_matches_vanilla() {
    check("RSF_HELI_FLEE", "heli/flee2/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ cargo.<size>.<seed>.json, or RSF_CARGO_JSON), the m2 map + colliders and a vanilla cargoship run"]
fn cargoship_matches_vanilla() {
    check("RSF_CARGO_WORLD", "events8/cargo1/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ cranes.json), the m2 map + colliders and a vanilla cargo-crane run"]
fn cargo_crane_matches_vanilla() {
    check("RSF_CRANE_WORLD", "ev1/cap-cargo-crane/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ ch47.json, or RSF_CH47_JSON), the m2 map + colliders and a vanilla ch47 run"]
fn ch47_matches_vanilla() {
    check("RSF_CH47_WORLD", "events9/ch47a/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ ch47.json), the m2 map + colliders and a vanilla ch47-reinforce run"]
fn ch47_reinforce_matches_vanilla() {
    check("RSF_CH47_REINFORCE", "ev29/reinf1/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ the twotier prefabs in radiation.<size>.<seed>.json), the m2 map + colliders and a vanilla puzzle-radiation run"]
fn puzzle_radiation_matches_vanilla() {
    check_start_list("RSF_PUZZLE_RAD", "ev31/puzrad3/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ deepsea.json, or RSF_DEEPSEA_JSON), the m2 map + colliders and a vanilla deepsea-cycle run"]
fn deepsea_cycle_matches_vanilla() {
    let log = std::env::var("RSF_DEEPSEA_CYCLE").unwrap_or_else(|_| format!("{OUT}/ev32/deepsea3/server.log"));
    // RSF_DEEPSEA_NAV=1: islands and ghost ships register their navmeshes (no vanilla tile record)
    let randlog = |c: &mut crate::config::ServerConfig| {
        c.determ.randlog = std::env::var("RSF_DEEPSEA_RANDLOG").ok().map(Into::into);
        if std::env::var("RSF_DEEPSEA_NAV").is_ok_and(|v| v == "1") {
            live_npcs(c);
            c.ai.npcs = std::env::var("RSF_NPC_TRUTH").ok().map(Into::into);
            // builds need a navmesh with its build payload (a det capture's start.navmesh)
            c.ai.navmesh = Some(std::env::var("RSF_DEEPSEA_NAVMESH").unwrap_or_else(|_| format!("{OUT}/vectors/npcw7/start.navmesh")).into());
            c.ai.navtiles_sync = true;
            c.map = format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map").into();
        }
    };
    // the manager's ServerTick and the spawners' LateSpawn run from the start list's handler
    world_check_cfg(&log, randlog, |w| {
        if let Ok(p) = std::env::var("RSF_DEEPSEA_JSON") {
            crate::deep_sea_open::load(w, std::path::Path::new(&p));
        }
        // the ghost ships' (and rigs') ScientistNPC2 poses against det-invokes (npc_world_sci2)
        if std::env::var("RSF_DEEPSEA_NAV").is_ok_and(|v| v == "1") {
            w.insert_resource(crate::npc::sci2::Sci2Poses::default());
        }
        crate::determinism::start::install_start_invokes(w);
    });
}

#[test]
#[ignore = "needs out/truth/26139947 (+ bradley.json), the m2 map + colliders and a vanilla bradley run"]
fn bradley_matches_vanilla() {
    check("RSF_BRADLEY_WORLD", "events11/bradley1/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ bradley.json), the m2 map + colliders and a vanilla bradley-guns run"]
fn bradley_guns_matches_vanilla() {
    check("RSF_BRADLEY_GUNS", "events11/guns2/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ bradley.json), the m2 map + colliders and a vanilla bradley-road run"]
fn bradley_road_matches_vanilla() {
    check("RSF_BRADLEY_ROAD", "events13/road2/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (entities.json with f15e), the m2 map + colliders and a vanilla f15 run"]
fn f15_matches_vanilla() {
    check("RSF_F15_WORLD", "ev26/f15a/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map + colliders and a vanilla deploy-turrets run; RSF_TEST_PHYSX=1 (fireball contacts)"]
fn deploy_turrets_matches_vanilla() {
    let log = std::env::var("RSF_TURRETS_WORLD").unwrap_or_else(|_| format!("{OUT}/bench-gt/deploy-turrets/server.log"));
    // the flame turret's fireballs roll onto each other (a nudged one isn't stationary): PhysX bodies
    let cfg = |c: &mut crate::config::ServerConfig| {
        if physx_on() {
            c.physx = true;
            c.map = format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map").into();
        }
    };
    world_check_cfg(&log, cfg, |_| {});
}

#[test]
#[ignore = "needs out/truth/26139947 (+ npcs.json), staged bradley.json (RSF_BRADLEY_JSON), the navmesh, the install and a vanilla bradley-crew run"]
fn bradley_crew_matches_vanilla() {
    // crew34: census brain draws and brain invokes name their NPC (tools/tap RandCensus, InvokeLog)
    let log = std::env::var("RSF_BRADLEY_CREW").unwrap_or_else(|_| format!("{OUT}/vectors/crew34/server.log"));
    let json = std::env::var("RSF_BRADLEY_JSON").unwrap_or_else(|_| format!("{OUT}/truth-stage/events12/bradley.json"));
    let cfg = |c: &mut crate::config::ServerConfig| {
        live_npcs(c);
        c.determ.randlog = std::env::var("RSF_NPC_RANDLOG").ok().map(Into::into);
        // with physx_on() the flamethrower's fireballs are PhysX bodies
        if physx_on() {
            c.physx = true;
            c.map = format!("{OUT}/m2-26139947/proceduralmap.1000.12345.289.map").into();
        }
    };
    let data = crate::events::bradley::data::BradleyData::from_json(&std::fs::read_to_string(json).expect("bradley.json")).unwrap();
    // the crew's invoke order and jitter under vanilla's ids
    let pairs = crate::determinism::census_pairs::NpcPairs::from_invokes(std::path::Path::new(&log).parent().unwrap(), "/npcplayer/");
    world_check_cfg(&log, cfg, |w| {
        w.insert_resource(data);
        w.insert_resource(crate::events::dump::AfterThinks::default());
        if let Some(p) = pairs {
            w.insert_resource(p);
        }
    });
}
