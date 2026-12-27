//! The vector bench's `RustNavDoorGates.ReassertInBounds`: a registry of the doors the recorded grid cells hold, in
//! their order, over an empty navmesh. It proves which doors the call hands to `ApplyDoors`; the writes themselves are
//! `doorcheck`'s.

use std::path::Path;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_nav::build::params::{BuildParams, Payload};
use serde_json::Value;

use super::{Bounds, DoorGates, Entry, MapInputs, Meshes, NavMesh};
use crate::npc::navbuild::{TerrainLayers, gates::DoorNav, statics::Index};
use crate::vector::{FromValue, Json, Vector, net_entity};

const TAG: &str = "Rust.Ai.Gen2.Nav.RustNavDoorGates.ReassertInBounds";
const GRID: &str = "Rust.Ai.Gen2.Nav.RustNavDoorGates.doorGrid";
const COUNT: &str = "Rust.Ai.Gen2.Nav.RustNavDoorGates.allDoors.Count";

fn bounds(v: &Value) -> Option<Bounds> {
    let at = |k: &str| {
        let a = v.get(k)?;
        Some([f32::from_value(a.get(0)?)?, f32::from_value(a.get(1)?)?, f32::from_value(a.get(2)?)?])
    };
    Some(Bounds { center: at("center")?, extents: at("extents")? })
}

fn gates(world: &World, v: &Vector) -> Result<DoorGates, String> {
    let path = crate::truth::per_world::require(world, "doornav").ok_or("no doornav truth")?;
    let doors = DoorNav::load(&path).ok_or("doornav truth unreadable")?;
    let terrain = TerrainLayers { size: 0.0, height: vec![], height_res: 0, alpha: vec![], alpha_res: 0 };
    let statics = Index { items: vec![], tunnels: vec![], vols: Default::default() };
    let mut g = DoorGates { inputs: Some(Arc::new(MapInputs { terrain, statics, doors, memo: Default::default() })), ..Default::default() };
    for id in v.pre.s.get(GRID).and_then(Value::as_array).ok_or("doorGrid not recorded")? {
        let e = net_entity(world, id)?.ok_or("a null door")?;
        if g.door(world, e).is_none() || !g.register_entry(world, e) {
            return Err(format!("door {id} is no gate here"));
        }
    }
    // the doors of other cells, of which the record has the count only
    let count = v.pre.s.get(COUNT).and_then(Value::as_u64).ok_or("allDoors.Count not recorded")? as usize;
    let elsewhere = count.checked_sub(g.doors.len()).ok_or("more doors in the cells than in allDoors")?;
    g.doors.extend((0..elsewhere).map(|_| Entry { e: Entity::PLACEHOLDER, grid: [0.0; 3], owners: None, refs: None }));
    Ok(g)
}

fn reassert_in_bounds(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let b = v.args.get("worldBounds").and_then(bounds).ok_or("worldBounds not recorded")?;
    let mut g = gates(world, v)?;
    let params = BuildParams { cell_size: 0.1, cell_height: 0.1, tile_size: 64.0, max_nodes: 16, ..Default::default() };
    let payload = Payload { version: 6, params, params_hi: params, bounds: b, tile_num: [1, 1] };
    let mut nav = NavMesh::empty(Path::new(&crate::vector::native_lib()), payload)?;
    g.reassert_in_bounds(world, &mut Meshes { default: &mut nav, ind: &mut [] }, &b);
    Ok(None)
}

crate::probe::inventory::submit! {
    crate::vector::Invoker { tag: TAG, site: concat!(module_path!(), "::reassert_in_bounds"), params: None, by_value: false, call: reassert_in_bounds }
}
