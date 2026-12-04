//! Body life: a launch (`launch`, `settle`) or a saved body at rest (`adopt_saved`) joins the
//! scene at the next step as its `kinds` body; poses go back into `Transform`.

use std::collections::HashMap;
use std::path::Path;

use bevy_ecs::prelude::*;
use rsf_physics::quat;

use super::kinds::{self, Kind};
use super::{PhysxBody, Scene};
use crate::entity::Transform;
use crate::entity::bounds::rotation_of;
use crate::entity::saved::Restored;
use crate::item_physics::ItemBody;
use crate::item_physics::net_position::{self, PositionTick};
use crate::math::unity::euler_angles;

/// `itemid` → world model prefab ids from `minStackSize` up: items.json's `worldModelPrefab`
/// (from `i32::MIN`), then each `worldModelOverrides` entry, through stringpool.json (world
/// models are not entity prefabs, so `Prefabs` lacks them). Key `GENERIC`: the fallback,
/// generic_world.prefab.
pub fn item_models(truth: &Path) -> Result<HashMap<i32, Vec<(i32, u32)>>, String> {
    let read = |name: &str| {
        let p = truth.join(name);
        std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
    };
    let pool = rsf_physics::library::read_stringpool(&read("stringpool.json")?).map_err(|e| e.to_string())?;
    let by_path: HashMap<&str, u32> = pool.iter().map(|(id, p)| (p.as_str(), *id)).collect();
    let list: Vec<serde_json::Value> = serde_json::from_str(&read("items.json")?).map_err(|e| format!("items.json: {e}"))?;
    let generic = by_path.get(crate::entity::world_item::GENERIC_WORLD_PREFAB).map(|&id| (GENERIC, vec![(i32::MIN, id)]));
    Ok(list
        .iter()
        .filter_map(|i| {
            let id = i.get("itemid")?.as_i64()? as i32;
            let path = i.get("worldModelPrefab")?.as_str()?;
            let mut models = vec![(i32::MIN, *by_path.get(path)?)];
            for o in i.get("worldModelOverrides").and_then(|o| o.as_array()).into_iter().flatten() {
                let min = o.get("minStackSize")?.as_i64()? as i32;
                models.push((min, *by_path.get(o.get("worldModel")?.as_str()?)?));
            }
            Some((id, models))
        })
        .chain(generic)
        .collect())
}

/// port: ItemDefinition.GetWorldModel — of `item_models`' list, the last whose size `amount`
/// reaches.
#[crate::probe::hit]
pub fn world_model(models: &[(i32, u32)], amount: i32) -> Option<u32> {
    models.iter().rev().find(|&&(min, _)| amount >= min).map(|&(_, id)| id)
}

/// `item_models` key of the fallback model (no item has id 0).
pub const GENERIC: i32 = 0;

/// A launch (`item_physics::launch_spinning`, `settle`) in PhysX mode: the body joins at the next step.
pub fn launch_spinning(world: &mut World, e: Entity, v: rsf_physics::Vec3, w: rsf_physics::Vec3) {
    world.entity_mut(e).insert(PhysxBody::Pending { v: [v.x, v.y, v.z], w: [w.x, w.y, w.z], asleep: false });
}

fn is_root(world: &World, e: Entity) -> bool {
    world.get::<Restored>(e).and_then(|r| r.0.parent.as_ref()).is_none_or(|p| p.uid.0 == 0)
}

/// Saved bodies (no launch) inside loaded cells join asleep where they lie, as vanilla's
/// Rigidbodies rest after load; in a replay, as vanilla held them at the start save (`saved`).
/// A replay's recorded track of one becomes its reference.
pub fn adopt_saved(world: &mut World) {
    let mut q = world.query_filtered::<(Entity, &Transform), (Without<PhysxBody>, Without<ItemBody>)>();
    let all: Vec<(Entity, rsf_physics::Vec3)> =
        q.iter(world).filter(|&(e, _)| kinds::kind(world, e).is_some() && is_root(world, e)).map(|(e, t)| (e, t.position.into())).collect();
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let found: Vec<Entity> = all.into_iter().filter(|(_, p)| s.cells.is_loaded(*p)).map(|(e, _)| e).collect();
    for e in found {
        let uid = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
        let body = match super::saved::restore(world, e, uid) {
            Some(r) => PhysxBody::Pending { v: r.v, w: r.w, asleep: r.asleep },
            None => PhysxBody::Pending { v: [0.0; 3], w: [0.0; 3], asleep: true },
        };
        world.entity_mut(e).insert(body);
        super::reference::adopt_track(world, e);
        if world.get::<PositionTick>(e).is_none() {
            net_position::start_with(world, e, net_position::RATE, false);
        }
    }
}

/// A body waiting to join: entity, its kind, velocity, angular velocity, asleep, position, rotation.
type Pending = (Entity, Kind, [f32; 3], [f32; 3], bool, [f32; 3], rsf_physics::Quat);

fn add(s: &mut Scene, (_, kind, v, w, asleep, p, r): Pending, rid: Option<u32>) -> Result<u32, String> {
    let built = kinds::build(s, kind, p, [r.x, r.y, r.z, r.w], v, w)?;
    super::ids::force(&mut s.world, rid);
    let id = s.world.add_dynamic([p[0], p[1], p[2], r.x, r.y, r.z, r.w], &built.shapes, &built.body)?;
    if built.lock != 0 {
        s.world.set_lock_flags(id, built.lock);
    }
    if built.reports {
        s.world.set_reports(id);
    }
    if asleep {
        s.world.sleep(id);
    }
    Ok(id)
}

/// A pending body: entity, velocity, angular velocity, asleep, position.
type Waiting = (Entity, [f32; 3], [f32; 3], bool, [f32; 3]);

/// Pending bodies join the scene for the step ending at `now` (a launch at its step: `grid`).
pub fn add_pending(world: &mut World, now: f32) {
    let ours = super::grid::index(now);
    let live_awake = world.query::<&PhysxBody>().iter(world).any(|b| matches!(b, PhysxBody::Live { asleep: false, .. }));
    let mut q = world.query::<(Entity, &PhysxBody, &Transform)>();
    let waiting: Vec<Waiting> = q
        .iter(world)
        .filter_map(|(e, b, t)| match *b {
            PhysxBody::Pending { v, w, asleep } => Some((e, v, w, asleep, [t.position.x, t.position.y, t.position.z])),
            _ => None,
        })
        .collect();
    for (e, v, w, asleep, p) in waiting {
        let Some(kind) = kinds::kind(world, e) else {
            world.entity_mut(e).remove::<PhysxBody>();
            continue;
        };
        let moving = live_awake || super::grid::waiting(world);
        if !asleep && !super::grid::due(world, e, ours, moving) {
            continue;
        }
        super::grid::joined(world, e);
        let pend = (e, kind, v, w, asleep, p, rotation_of(world, e));
        if tracing::enabled!(target: "physx_trace", tracing::Level::DEBUG) {
            let uid = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
            let tracked = world.get::<crate::item_physics::track::Track>(e).is_some();
            tracing::debug!(target: "physx_trace", "add uid {uid} {kind:?} at {p:?} q {:?} v {v:?} w {w:?} asleep {asleep} tracked {tracked}", pend.6);
        }
        let rid = super::ids::vanilla(world, e);
        let Some(added) = world.get_non_send_mut::<Scene>().map(|mut s| add(&mut s, pend, rid)) else { return };
        match added {
            Ok(id) => {
                if tracing::enabled!(target: "physx_trace", tracing::Level::DEBUG)
                    && let Some(s) = world.get_non_send::<Scene>()
                {
                    tracing::debug!(target: "physx_trace", "added body {id} rid {:?}", s.world.rigid_id(id, false));
                }
                if let Some(dv) = world.entity_mut(e).take::<crate::item_physics::VelocityChange>()
                    && let Some(mut s) = world.get_non_send_mut::<Scene>()
                {
                    s.world.add_velocity_change(id, [dv.0.x, dv.0.y, dv.0.z]);
                }
                world.entity_mut(e).insert(PhysxBody::Live { id, asleep });
                if matches!(kind, Kind::FireBall { .. }) {
                    world.entity_mut(e).insert(super::interp::Interp::at(p));
                }
                super::reference::record(world, e, p);
            }
            Err(err) => {
                tracing::warn!("physx: {kind:?}: {err}: left where it is");
                world.entity_mut(e).insert(PhysxBody::Left);
            }
        }
    }
}

/// Bodies whose entity was killed, picked up or emptied leave the scene.
pub fn remove_gone(world: &mut World) {
    let Some(live) = world.get_non_send_mut::<Scene>().map(|mut s| std::mem::take(&mut s.bodies)) else { return };
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let kept: Vec<u32> = q
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } => kinds::kind(world, e).map(|_| id),
            _ => None,
        })
        .collect();
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    for id in live.into_iter().filter(|id| !kept.contains(id)) {
        s.world.remove_dynamic(id);
    }
    s.bodies = kept;
}

/// Each awake body's pose into its `Transform` (`transform.hasChanged` for its position tick);
/// a body falling asleep is reported against the replay's reference.
pub fn write_back(world: &mut World, now: f32) {
    let mut q = world.query::<(Entity, &PhysxBody)>();
    let live: Vec<(Entity, u32, bool)> = q
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, asleep } => Some((e, id, asleep)),
            _ => None,
        })
        .collect();
    let Some(s) = world.get_non_send::<Scene>() else { return };
    let states: Vec<(Entity, u32, bool, rsf_physx::State)> = live.into_iter().map(|(e, id, a)| (e, id, a, s.world.state(id))).collect();
    let mut moved = Vec::new();
    for (e, id, was_asleep, st) in states {
        let asleep = st.sleeping == 1;
        if was_asleep && asleep {
            continue;
        }
        if tracing::enabled!(target: "physx_trace", tracing::Level::DEBUG) {
            let uid = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
            tracing::debug!(target: "physx_trace", "step {now:.4} uid {uid} p {:?} q {:?} v {:?} w {:?} sleep {}", st.p, st.q, st.v, st.w, st.sleeping);
        }
        let pos = crate::math::Vec3::new(st.p[0], st.p[1], st.p[2]);
        let rot: crate::math::Vec3 = euler_angles(quat(st.q[0], st.q[1], st.q[2], st.q[3])).into();
        let mut changed = false;
        if let Some(mut tf) = world.get_mut::<Transform>(e)
            && (tf.position != pos || tf.rotation != rot)
        {
            tf.position = pos;
            tf.rotation = rot;
            moved.push(e);
            changed = true;
            if let Some(mut tick) = world.get_mut::<PositionTick>(e) {
                tick.changed = true;
            }
        }
        world.entity_mut(e).insert(PhysxBody::Live { id, asleep });
        if super::thrown::after_step(world, e, &st, changed, asleep && !was_asleep) {
            continue;
        }
        super::reference::record(world, e, st.p);
        if asleep && !was_asleep {
            super::reference::report(world, e, now, &st);
        }
    }
    for e in moved {
        crate::entity::colliders::move_colliders(world, e);
    }
}
