//! Dropped-item bodies: vanilla's `DroppedItem` Rigidbody (`SetupRigidbody`: drag 0.1/0.1,
//! ContinuousSpeculative, sleepThreshold 0.05, mass 1 = `UpdateItemMass` without contents) over
//! the item's world model colliders (`PostInitShared`), layer 31; poses back into `Transform`.

use std::collections::HashMap;
use std::path::Path;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, quat};
use rsf_physx::dropped::{DROPPED_LAYER, body_parts, body_shapes};
use rsf_physx::{Body, body_flag};

use super::{PhysxBody, Scene};
use crate::entity::world_item::WorldItem;
use crate::entity::Transform;
use crate::item_physics::net_position::PositionTick;
use crate::math::unity::{euler, euler_angles};

/// `itemid` → world model prefab id: items.json's `worldModelPrefab` through stringpool.json
/// (world models are not entity prefabs, so `Prefabs` lacks them). Key `GENERIC`: the
/// fallback, generic_world.prefab.
pub fn item_models(truth: &Path) -> Result<HashMap<i32, u32>, String> {
    let read = |name: &str| {
        let p = truth.join(name);
        std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
    };
    let pool = rsf_physics::library::read_stringpool(&read("stringpool.json")?).map_err(|e| e.to_string())?;
    let by_path: HashMap<&str, u32> = pool.iter().map(|(id, p)| (p.as_str(), *id)).collect();
    let list: Vec<serde_json::Value> = serde_json::from_str(&read("items.json")?).map_err(|e| format!("items.json: {e}"))?;
    let generic = by_path.get(crate::entity::world_item::GENERIC_WORLD_PREFAB).map(|&id| (GENERIC, id));
    Ok(list
        .iter()
        .filter_map(|i| {
            let id = i.get("itemid")?.as_i64()? as i32;
            let path = i.get("worldModelPrefab")?.as_str()?;
            Some((id, *by_path.get(path)?))
        })
        .chain(generic)
        .collect())
}

/// `item_models` key of the fallback model (no item has id 0).
const GENERIC: i32 = 0;

/// `item_physics::launch`'s body for a dropped item in PhysX mode: it joins at the next step.
pub fn launch(world: &mut World, e: Entity, velocity: rsf_physics::Vec3) {
    world.entity_mut(e).insert(PhysxBody::Pending([velocity.x, velocity.y, velocity.z]));
}

fn body(v: [f32; 3]) -> Body {
    Body {
        mass: 1.0,
        inertia: [1.0; 3],
        com_pose: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        linear_damping: 0.1,
        angular_damping: 0.1,
        sleep_threshold: 0.05,
        stabilization_threshold: 0.01,
        max_angular_velocity: 7.0,
        max_depenetration_velocity: 10.0,
        pos_iters: 3,
        vel_iters: 1,
        body_flags: body_flag::ENABLE_SPECULATIVE_CCD,
        lin_vel: v,
        ang_vel: [0.0; 3],
        wake_counter: -1.0,
        compute_mass: 1,
    }
}

/// Unity's rotation of a fresh `DroppedItem`: `Item.Drop`'s default (zero) quaternion is identity.
fn rotation(tf: &Transform) -> Quat {
    let q = euler(tf.rotation.into());
    if q.x == 0.0 && q.y == 0.0 && q.z == 0.0 && q.w == 0.0 { Quat::IDENTITY } else { q }
}

/// A launch waiting for its body: entity, velocity, position, rotation, itemid.
type Pending = (Entity, [f32; 3], [f32; 3], Quat, i32);

fn add(s: &mut Scene, (_, v, p, r, itemid): Pending) -> Result<u32, String> {
    let Scene { world: px, models, item_models, .. } = s;
    let model = item_models.get(&itemid).or_else(|| item_models.get(&GENERIC));
    let parts = model.map_or_else(Vec::new, |&id| models.placed_parts(id, rsf_physics::Vec3::ZERO, Quat::IDENTITY, rsf_physics::Vec3::ONE));
    let actors = body_parts(&parts, p, DROPPED_LAYER);
    if actors.is_empty() {
        return Err("no world model colliders: left where it is".into());
    }
    px.add_dynamic([p[0], p[1], p[2], r.x, r.y, r.z, r.w], &body_shapes(&actors), &body(v))
}

pub fn add_pending(world: &mut World) {
    let mut q = world.query::<(Entity, &PhysxBody, &Transform, &WorldItem)>();
    let pending: Vec<Pending> = q
        .iter(world)
        .filter_map(|(e, b, t, w)| match *b {
            PhysxBody::Pending(v) => Some((e, v, [t.position.x, t.position.y, t.position.z], rotation(t), w.0.itemid)),
            PhysxBody::Live { .. } => None,
        })
        .collect();
    if pending.is_empty() {
        return;
    }
    for pend in pending {
        let (e, itemid, at) = (pend.0, pend.4, pend.2);
        let Some(added) = world.get_non_send_mut::<Scene>().map(|mut s| add(&mut s, pend)) else { return };
        match added {
            Ok(id) => {
                world.entity_mut(e).insert(PhysxBody::Live { id, asleep: false });
                super::reference::record(world, e, at);
            }
            Err(err) => {
                tracing::warn!("physx: item {itemid}: {err}");
                world.entity_mut(e).remove::<PhysxBody>();
            }
        }
    }
}

/// Bodies whose entity was killed or picked up leave the scene.
pub fn remove_gone(world: &mut World) {
    let Some(live) = world.get_non_send_mut::<Scene>().map(|mut s| std::mem::take(&mut s.bodies)) else { return };
    let mut q = world.query::<(&PhysxBody, Has<WorldItem>)>();
    let kept: Vec<u32> = q.iter(world).filter_map(|(b, item)| match (*b, item) {
        (PhysxBody::Live { id, .. }, true) => Some(id),
        _ => None,
    }).collect();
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
            PhysxBody::Pending(_) => None,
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
        let pos = crate::math::Vec3::new(st.p[0], st.p[1], st.p[2]);
        let rot: crate::math::Vec3 = euler_angles(quat(st.q[0], st.q[1], st.q[2], st.q[3])).into();
        if let Some(mut tf) = world.get_mut::<Transform>(e)
            && (tf.position != pos || tf.rotation != rot)
        {
            tf.position = pos;
            tf.rotation = rot;
            moved.push(e);
            if let Some(mut tick) = world.get_mut::<PositionTick>(e) {
                tick.changed = true;
            }
        }
        world.entity_mut(e).insert(PhysxBody::Live { id, asleep });
        super::reference::record(world, e, st.p);
        if asleep && !was_asleep {
            super::reference::report(world, e, now, &st);
        }
    }
    for e in moved {
        crate::entity::colliders::move_colliders(world, e);
    }
}
