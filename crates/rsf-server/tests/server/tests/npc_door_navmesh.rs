//! `RustNavDoorGates` on an independent navmesh: a scientist walks through a closed NPC door and plans round
//! the leaf once it opens (det-critters: scientist 24510 at frame 180). Needs vanilla's libRustNative; without it
//! nothing is checked.

use std::sync::Arc;

use rsf_ai::agent::tick::Frame;
use rsf_ai::agent::{Agent, Params};
use rsf_nav::NavMesh;
use rsf_nav::build::params::{BuildParams, Payload};
use rsf_nav::build::tile::{Knobs, Shape, Source, mul_point};
use rsf_physics::library::Trs;
use rsf_physics::v3;
use serde_json::json;

use super::base_harness::*;
use super::building::id_of;
use super::privilege::entity;
use crate::animal::brain::Excl;
use crate::base::door_model::DoorState;
use crate::entity::{Networkable, Transform};
use crate::npc::brain::NpcAi;
use crate::npc::brain::data::NpcData;
use crate::npc::navbuild::indnav::IndNav;
use crate::npc::navbuild::statics::Index;
use crate::npc::navbuild::{MapInputs, TerrainLayers, doorflags, gates, matrix};
use crate::npc::sci2::doors;

const LIB: &str = "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so";
/// The middle of the swung leaf's slab across the strip, door-local.
const LEAF_Z: f32 = -0.65;

/// `NavMeshBuildParams`' defaults, but no smallest region: the strip is one small room.
fn params() -> BuildParams {
    BuildParams {
        cell_size: 0.25 / 3.0,
        cell_height: 0.25 / 3.0,
        agent_height: 1.7,
        agent_radius: 0.25,
        agent_max_climb: 0.4,
        agent_max_slope: 45.0,
        tile_size: 512.0,
        partition_type: 0,
        max_nodes: 2048,
        min_region_size_meters: 0.0,
        filter_low_hanging_obstacles: 1,
        filter_ledge_spans: 1,
        filter_walkable_low_height_spans: 1,
        build_detail_mesh: 1,
    }
}

/// The industrial door's gate (doornav.json), its doorway as wide as the strip.
fn door_nav(prefab: u32) -> gates::DoorNav {
    let slab = json!([[0.607_836_84, 0.865_873_93, -0.648_922_4], [0.705_558_7, 1.363_625_9, 0.206_576_63]]);
    let text = json!({"doors": [], "prefabs": [{
        "prefabID": prefab, "isNavGate": true, "isNpcOpenable": true, "canReverseOpen": false, "hasNavSwingLeaf": true,
        "apertureRaw": [[0.015_891, 1.160_529, 0.0], [0.065_156, 1.058_684, 2.0]],
        "leafRegion": slab, "leafRestSlabs": [slab], "leafReverseSlabStart": 1, "colliders": []
    }]});
    let path = std::env::temp_dir().join(format!("rsf-door-navmesh-{}.json", std::process::id()));
    std::fs::write(&path, text.to_string()).unwrap();
    let nav = gates::DoorNav::load(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    nav
}

#[test]
fn an_opened_door_turns_a_scientist_on_an_independent_navmesh() {
    let lib = std::path::Path::new(LIB);
    if !lib.exists() {
        println!("no libRustNative: not checked");
        return;
    }
    let (mut b, f) = base(0.0, 0.0, 85);
    let (d, _) = door(&mut b, &f);
    let e = entity(&b, id_of(&d)).unwrap();
    let walker = b.player();
    let w = b.h.sim.world_mut();
    w.get_mut::<DoorState>(e).unwrap().can_npc_open = true;
    let at = w.get::<Transform>(e).unwrap().position;
    let (position, rotation) = crate::entity::child_colliders::pose(w, e);
    let m = matrix::trs(&Trs { position, rotation, scale: v3(1.0, 1.0, 1.0) });
    let world_at = |p: [f32; 3]| {
        let v = mul_point(&m, p);
        [v.x, v.y, v.z]
    };

    let doors_nav = door_nav(w.get::<Networkable>(e).unwrap().prefab_id);
    let gate = gates::gate_door(&doors_nav, w, e, w.get::<Networkable>(e).unwrap().prefab_id, m).unwrap();
    let payload = Payload { version: 6, params: params(), params_hi: params(), bounds: Default::default(), tile_num: [1, 1] };
    let own = |x: f32| IndNav::new("rig".into(), v3(x, at.y, at.z), [0.0, 0.0, 0.0, 1.0], [14.0, 6.0, 14.0], false, false, &payload);
    let (far, near) = (own(at.x + 500.0), own(at.x));
    let mut ind = vec![far.mesh(Some(lib)), near.mesh(Some(lib))];
    let mut floor = m;
    let c = world_at([0.0, -0.1, 0.0]);
    floor[3] = [c[0], c[1], c[2], 1.0];
    let strip = Source { shape: Shape::Box { size: [10.0, 0.2, 3.0] }, transform: floor, force_unwalkable: false };
    let volumes = gates::volumes(&[gate], 0.25);
    let tile = ind[1].nav.as_mut().unwrap().get_mut().build_tile(&near.grid, &params(), 0, 0, None, &[strip], &volumes, Knobs::default()).unwrap();
    assert!(ind[1].land([0, 0], Some(&tile)));

    let default = NavMesh::empty(lib, near.grid.p).unwrap();
    let data = NpcData { classes: Default::default(), zones: vec![], dwellings: Default::default(), entity_zones: Default::default(), npc_zones: Arc::new([]) };
    w.insert_resource(NpcAi { data, nav: Some(Excl::new(default)), ind, used: Default::default(), zones: vec![] });
    w.insert_resource(doorflags::DoorGates::default());
    doorflags::register(w, e);
    let terrain = TerrainLayers { size: 0.0, height: vec![], height_res: 0, alpha: vec![], alpha_res: 0 };
    let statics = Index { items: vec![], tunnels: vec![], vols: Default::default() };
    doorflags::start(w, Arc::new(MapInputs { terrain, statics, doors: doors_nav, memo: Default::default() }), None);
    doorflags::on_door_toggled(w, e);

    let (from, to) = (world_at([4.0, 0.0, LEAF_Z]), world_at([-4.0, 0.0, LEAF_Z]));
    let mut ai = w.resource_mut::<NpcAi>();
    let nav = ai.ind[1].nav.as_mut().unwrap().get_mut();
    let through = |npc: bool| nav.calculate_path(&mut 0, from, to, npc).is_some_and(|p| !p.partial);
    assert!(!through(false), "a closed door stops who can't open it");
    assert!(through(true), "a closed NPC door lets a scientist plan through");
    let p = Params { agent_type_radius: 0.25, can_open_doors: true, update_position: true, ..Default::default() };
    let mut agent = Agent::new(nav, p, from, [0.0, 0.0, 0.0, 1.0]);
    let frame = Frame { dt: 0.03, smooth_dt: 0.03, time: 6.0 };
    assert!(agent.set_destination(nav, to, frame.time));
    agent.tick(nav, frame);
    // a corner's offset across the strip from the leaf's middle
    let off = |a: &Agent| {
        let z = |c: &[f32; 3]| (c[0] - at.x) * m[2][0] + (c[2] - at.z) * m[2][2];
        a.corners().0.iter().map(|c| (z(c) - LEAF_Z).abs()).fold(0.0, f32::max)
    };
    assert!(off(&agent) < 0.01, "straight through the closed door: {:?}", agent.corners());
    let goal = agent.destination();

    w.get_mut::<Transform>(walker).unwrap().position = crate::math::Vec3 { x: at.x + 2.988, ..at };
    assert!(doors::try_open_doors(w, walker, true));
    assert!(crate::base::flags::has(w, e, crate::base::flags::OPEN));
    let mut ai = w.resource_mut::<NpcAi>();
    agent.tick(ai.ind[1].nav.as_mut().unwrap().get_mut(), frame);
    // the slab's edge, rounded to the navmesh's cells
    let edge = 0.206_576_63 - params().cell_size;
    assert!(off(&agent) > edge, "round the open leaf: {:?}", agent.corners());
    assert_eq!(agent.destination(), goal);
}
