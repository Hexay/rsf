//! One vector on the bench: build `pre` (saved nodes through `persist::load::spawn_records`,
//! save-less ones from their prefab, then registered setters, statics, clock, Random state),
//! call, observe, and restore the bench whatever happened (a panic is re-raised after).

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use base64::Engine as _;
use bevy_ecs::error::FallbackErrorHandler;
use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Message};
use rsf_vectors::Vector;
use rsf_vectors::check::Observed;
use serde_json::{Map, Value};

use super::Json;
use super::fields::{self, SPAWN_KEYS};
use crate::entity::{NetId, NetIds, NetIndex, Networkable};
use crate::net::Outbox;
use crate::rand::shared::Shared;
use crate::sim::{RealTimeSkew, SimTime};

/// `BasePlayer.PlayerFlags.Sleeping`.
const SLEEPING: i32 = 16;

type Call =fn(&mut World, &Vector) -> Result<Option<Json>, String>;

/// What the bench held before the vector.
struct Before {
    entities: HashSet<Entity>,
    ids: NetIds,
    time: SimTime,
    skew: Option<f32>,
    shared: bool,
    /// Convars the vector set, with their bench values.
    undo: Vec<(String, String)>,
}

pub fn run(world: &mut World, v: &Vector, call: Call) -> Result<Observed, String> {
    let mut before = Before {
        entities: world.query::<Entity>().iter(world).collect(),
        ids: world.resource::<NetIds>().clone(),
        time: *world.resource::<SimTime>(),
        skew: world.get_resource::<RealTimeSkew>().map(|s| s.0),
        shared: world.contains_resource::<Shared>(),
        undo: Vec::new(),
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build_call_observe(world, v, call, &mut before)));
    restore(world, before);
    r.unwrap_or_else(|p| std::panic::resume_unwind(p))
}

fn build_call_observe(world: &mut World, v: &Vector, call: Call, before: &mut Before) -> Result<Observed, String> {
    // the clock first: loads turn saved relative times (`x - Time.time`) back into absolute ones
    if let (Some(t), Some(f)) = (v.pre.time(), v.pre.frame()) {
        let mut st = world.resource_mut::<SimTime>();
        st.now = Duration::from_secs_f64(f64::from(t));
        st.frame = f as u64;
        if let Some(rt) = v.pre.realtime() {
            world.insert_resource(RealTimeSkew(rt - t));
        }
    }
    build_nodes(world, v)?;
    for n in &v.pre.nodes {
        let e = n.id.and_then(|id| entity(world, id)).ok_or_else(|| format!("node {} not built", n.ty))?;
        for (k, val) in &n.v {
            if !val.is_null() && !SPAWN_KEYS.contains(&k.as_str()) {
                fields::set(world, e, k, val).map_err(|why| format!("pre {}.{k}: {why}", n.ty))?;
            }
        }
    }
    for (k, val) in &v.pre.s {
        fields::set_static(world, k, val, &mut before.undo).map_err(|why| format!("pre static {k}: {why}"))?;
    }
    if let Some(s) = v.pre.rng {
        world.insert_resource(Shared::at_state(s.map(|w| w as u32)));
    }
    let ret = call(world, v)?;
    Ok(observe(world, v, ret))
}

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|&e| world.get_entity(e).is_ok())
}

fn decode(b64: &str) -> Result<ProtoEntity, String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
    ProtoEntity::decode(&bytes, Limits::NONE).map_err(|e| format!("save: {e:?}"))
}

/// Saved nodes as a load would make them; then save-less ones from `prefabID` and the recorded
/// pose (a child another node's spawn already made is kept).
fn build_nodes(world: &mut World, v: &Vector) -> Result<(), String> {
    for id in v.pre.nodes.iter().filter_map(|n| n.id) {
        if entity(world, id).is_some() {
            return Err(format!("net id {id} is a bench entity"));
        }
    }
    let records = v.pre.nodes.iter().filter_map(|n| n.save.as_deref()).map(decode).collect::<Result<Vec<_>, _>>()?;
    // TODO: load an awake player as awake; spawn_records makes every player record a sleeper
    if records.iter().any(|r| r.base_player.as_ref().is_some_and(|p| p.player_flags & SLEEPING == 0)) {
        return Err("awake player node (loads as a sleeper)".into());
    }
    crate::persist::load::spawn_records(world, &records)?;
    for n in v.pre.nodes.iter().filter(|n| n.save.is_none()) {
        let Some(id) = n.id else { continue };
        if entity(world, id).is_some() {
            continue;
        }
        let prefab = n.v.get("prefabID").and_then(Value::as_u64).ok_or_else(|| format!("node {}#{id}: no save, no prefabID", n.ty))?;
        let pos = n.v.get("transform.position").and_then(<crate::math::Vec3 as super::FromValue>::from_value).unwrap_or_default();
        let rot = n.v.get("transform.rotation").and_then(<rsf_physics::Quat as super::FromValue>::from_value);
        let euler = rot.map(crate::math::unity::euler_angles).map(|r| crate::math::Vec3::new(r.x, r.y, r.z)).unwrap_or_default();
        let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
        let e = crate::entity::spawn::create_prefab_as(world, Some(NetId(id)), prefab as u32, pos, euler, one)
            .ok_or_else(|| format!("node {}#{id}: prefab {prefab} not spawnable", n.ty))?;
        crate::lifecycle::server_init(world, e);
    }
    Ok(())
}

fn observe(world: &World, v: &Vector, ret: Option<Json>) -> Observed {
    let mut obs = Observed { ret, ..Default::default() };
    let clock = world.resource::<SimTime>();
    let info = crate::entity::save::SaveInfo::disk(clock.seconds(), clock.frame);
    for n in &v.pre.nodes {
        let Some(id) = n.id else { continue };
        let Some(e) = entity(world, id) else {
            obs.destroyed.insert(id);
            continue;
        };
        if n.save.is_some()
            && let Some(bytes) = crate::entity::save::save(world, e, info).and_then(|p| p.to_bytes().ok())
        {
            obs.saves.insert(id, bytes);
        }
        let post = v.post.node(id).map(|p| &p.v);
        let keys: BTreeMap<&String, ()> = n.v.keys().chain(post.into_iter().flat_map(|p| p.keys())).map(|k| (k, ())).collect();
        let read: Map<String, Value> = keys.into_keys().filter_map(|k| Some((k.clone(), fields::read(world, e, k)?))).collect();
        obs.nodes.insert(id, read);
    }
    for k in v.pre.s.keys() {
        if let Some(val) = fields::read_static(world, k) {
            obs.statics.insert(k.clone(), val);
        }
    }
    if v.pre.rng.is_some() {
        obs.rng = world.get_resource::<Shared>().map(|s| s.g.s.map(i64::from));
    }
    obs
}

fn restore(world: &mut World, before: Before) {
    for (name, old) in &before.undo {
        crate::conn::convars::get_or_set(world, name, Some(old));
    }
    if !before.shared {
        world.remove_resource::<Shared>();
    }
    match before.skew {
        Some(s) => world.insert_resource(RealTimeSkew(s)),
        None => _ = world.remove_resource::<RealTimeSkew>(),
    }
    world.insert_resource(before.time);
    let new: Vec<Entity> = world.query::<Entity>().iter(world).filter(|e| !before.entities.contains(e)).collect();
    // a parent's despawn takes its children: their own queued despawns then fail, harmlessly
    let handler = world.get_resource::<FallbackErrorHandler>().copied();
    world.insert_resource(FallbackErrorHandler(bevy_ecs::error::ignore));
    for e in new {
        if let Some(n) = world.get::<Networkable>(e).cloned() {
            world.resource_mut::<NetIndex>().0.remove(&n.id);
            if let Some(g) = n.group {
                world.resource_mut::<crate::entity::groups::Groups>().leave(g, n.id);
            }
        }
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    world.flush();
    match handler {
        Some(h) => world.insert_resource(h),
        None => _ = world.remove_resource::<FallbackErrorHandler>(),
    }
    world.resource_mut::<NetIndex>().0.retain(|_, e| before.entities.contains(e));
    world.insert_resource(before.ids);
    world.insert_resource(Outbox::default());
}
