//! Gen2 brains on the bench: `rsf.ai`'s prefab data and the det capture's navmesh, loaded once
//! and lent to a vector that records a brain component (`brain::vector::PARTS`) or calls a
//! `Rust.Ai.Gen2.` fn; each pre animal of a covered class gets a brain as InitShared leaves it,
//! then the component fields the vector records. Other vectors see no `Ai`, as before.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use bevy_ecs::prelude::{Entity, Resource, World};
use rsf_vectors::format::Node;
use serde_json::{Map, Value};

use super::{Vector, net_entity};
use crate::animal::brain::{Ai, Excl, livestock_vector, vector as brain};

/// The bench's `Ai`, outside the world between Gen2 vectors.
#[derive(Resource)]
pub struct BenchAi(Ai);

const GET_EYE_TRANSFORM: &str = "Rust.Ai.Gen2.SenseComponent.GetEyeTransform";

/// `RSF_RUSTNATIVE` else the install's libRustNative (regress's default).
pub fn native_lib() -> String {
    std::env::var("RSF_RUSTNATIVE").unwrap_or_else(|_| "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so".into())
}

/// No navmesh = brains without agents.
pub fn load(root: &Path, world: &mut World) {
    let text = std::fs::read_to_string(root.join("data/ai/prefabs-26139947.jsonl")).unwrap_or_default();
    let prefabs: HashMap<String, Arc<rsf_ai::prefab::Prefab>> = rsf_ai::prefab::load(&text).into_iter().map(|(c, p)| (c, Arc::new(p))).collect();
    let mesh = root.join("out/m2-26139947/proceduralmap.1000.12345.289.sav.navmesh");
    let lib = native_lib();
    let nav = rsf_nav::NavMesh::load(Path::new(&lib), &mesh, 1).map_err(|e| tracing::warn!("vector bench: no navmesh ({e}): Gen2 brains get no agent")).ok();
    // what `livestock_vector::attach` opens its host from
    let cfg = &mut world.resource_mut::<crate::ServerConfig>().ai;
    cfg.prefabs = Some(root.join("data/ai/prefabs-26139947.jsonl"));
    (cfg.livestock_native, cfg.livestock_navmesh) = (Some(lib.into()), Some(mesh));
    world.insert_resource(BenchAi(Ai { prefabs, nav: nav.map(Excl::new), teams: rsf_ai::prefab::teams(&text), corpse_teams: rsf_ai::prefab::corpse_source_teams(&text), ..Default::default() }));
}

fn wants_brains(v: &Vector) -> bool {
    v.f.starts_with("Rust.Ai.Gen2.") || v.pre.nodes.iter().any(|n| brain::PARTS.contains(&n.ty.as_str()))
}

/// Lends the bench's `Ai` and gives the pre animals brains (after `build_nodes`).
pub fn host(world: &mut World, v: &Vector) -> Result<(), String> {
    if !wants_brains(v) {
        return Ok(());
    }
    check(v)?;
    let Some(BenchAi(ai)) = world.remove_resource::<BenchAi>() else { return Ok(()) };
    world.insert_resource(ai);
    for id in v.pre.nodes.iter().filter_map(|n| n.id) {
        if let Some(e) = net_entity(world, &Value::from(id))? {
            let _ = brain::attach(world, e) || livestock_vector::attach(world, e);
        }
    }
    Ok(())
}

/// The bench's `Ai` back out of the world (scope restore).
pub fn release(world: &mut World) {
    if let Some(ai) = world.remove_resource::<Ai>() {
        world.insert_resource(BenchAi(ai));
        livestock_vector::release(world);
    }
}

/// Pre node `n`'s field `k` on `e`: a brain component's (`part`: `n` is a located component),
/// else the `watch::Field` registry's `path`.
pub fn set_field(world: &mut World, e: Entity, n: &Node, part: bool, k: &str, path: &str, val: &Value) -> Result<(), String> {
    let brain = match part {
        true => world.contains_resource::<Ai>().then(|| brain::set(world, e, &n.ty, k, val)).flatten(),
        false => brain::set_owner(world, e, k, val),
    };
    brain.unwrap_or_else(|| super::fields::set(world, e, path, val))
}

/// A vector that reaches `GetEyeTransform`'s FindLKP with a target needs the sense memory
/// (`entitiesWeAreAwareOf`, `recentAttackers`), which captures before 2026-11-23 lack.
fn check(v: &Vector) -> Result<(), String> {
    if !(v.f == GET_EYE_TRANSFORM || v.calls.iter().any(|c| c.f == GET_EYE_TRANSFORM)) {
        return Ok(());
    }
    let unrecorded = |n: &Node| n.v.get("Target").is_some_and(|t| !t.is_null()) && !(n.v.contains_key("entitiesWeAreAwareOf") && n.v.contains_key("recentAttackers"));
    match v.pre.nodes.iter().filter(|n| n.ty == "SenseComponent").any(unrecorded) {
        true => Err("pre SenseComponent: a Target, but FindLKP's sense memory is unrecorded (no entitiesWeAreAwareOf/recentAttackers)".into()),
        false => Ok(()),
    }
}

/// The brain fields pre or post names on each brain component node, read after the call.
pub fn observe(world: &mut World, v: &Vector) -> HashMap<(u64, String), Map<String, Value>> {
    let mut out = HashMap::new();
    if !world.contains_resource::<Ai>() {
        return out;
    }
    for n in v.pre.nodes.iter().filter(|n| brain::PARTS.contains(&n.ty.as_str())) {
        let Some((host, at)) = n.part() else { continue };
        let Ok(Some(e)) = net_entity(world, &Value::from(host)) else { continue };
        let post = v.post.part(host, at);
        let mut keys: Vec<&str> = n.v.keys().chain(post.into_iter().flat_map(|p| p.v.keys())).map(String::as_str).collect();
        keys.sort_unstable();
        keys.dedup();
        out.insert((host, at.to_owned()), brain::read(world, e, &n.ty, &keys));
    }
    // a livestock entity node's owner fields, keyed with an empty `at`
    for n in &v.pre.nodes {
        let Some(id) = n.id else { continue };
        let Ok(Some(e)) = net_entity(world, &Value::from(id)) else { continue };
        let keys: Vec<&str> = n.v.keys().chain(v.post.node(id).into_iter().flat_map(|p| p.v.keys())).map(String::as_str).collect();
        if let Some(m) = brain::read_owner(world, e, &keys) {
            out.insert((id, String::new()), m);
        }
    }
    out
}
