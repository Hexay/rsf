//! The heli wreck's crates (`LockedByEntCrate`): locked and burning while the fireball spawned
//! on each lives; its 1 s `Think` unlocks the crate once the fireball is gone.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use crate::base::flags::{self, LOCKED, ON_FIRE};
use crate::entity::bounds::StoredRotation;
use crate::entity::net_cached::with_query;
use crate::math::unity;

/// `lockingEnt` and the `Think` invoke's next due (`Time.time`).
#[derive(Component, Debug, Clone, Copy)]
pub struct CrateLock {
    pub by: Entity,
    pub next: f32,
}

/// A gib source piece: local position, rotation, renderer name (`ServerGib._gibName`).
pub type GibPose = (PVec3, Quat, String);

/// A truth `gibs` entry's `name`.
pub fn gib_name(g: &serde_json::Value) -> String {
    g.get("name").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned()
}

/// `CreateEntity(path, pos, rot)` + `Spawn`.
pub fn spawn_rotated(world: &mut World, path: &str, pos: PVec3, rot: Quat) -> Option<Entity> {
    let stored = StoredRotation::new(rot);
    let euler = stored.euler;
    crate::events::spawn_with(world, path, pos.into(), move |w, e| {
        if let Some(mut tf) = w.get_mut::<crate::entity::Transform>(e) {
            tf.rotation = euler;
        }
        w.entity_mut(e).insert(stored);
    })
}

/// port: ServerGib.CreateGibs — one `HelicopterDebris` per gib source piece, 0.5 m out from its
/// spot on the heli, launched at `inherit` + 3 m/s outward, spinning at 1 rad/s about the
/// `Vector3Ex.Range` draw; the pieces ignore each other (`item_physics::gib`).
#[crate::probe::hit]
pub fn create_gibs(world: &mut World, pos: PVec3, rot: Quat, inherit: PVec3) -> u32 {
    let data = &world.resource::<super::data::HeliData>().params;
    let (path, gibs) = (data.gib_prefab.clone(), data.gibs.clone());
    create_gibs_from(world, &path, &gibs, pos, rot, inherit)
}

/// `ServerGib.CreateGibs` of `path`'s pieces (`gibs`: their local poses); their ignore group
/// (0 = none created).
pub fn create_gibs_from(world: &mut World, path: &str, gibs: &[GibPose], pos: PVec3, rot: Quat, inherit: PVec3) -> u32 {
    if path.is_empty() {
        return 0;
    }
    let group = crate::item_physics::gib::next_group(world);
    for (index, (lp, lr, name)) in gibs.iter().enumerate() {
        let (lp, lr) = (*lp, *lr);
        let n = unity::normalized_v(lp);
        let at = pos + unity::rotate(rot, lp) + n * 0.5;
        let stored = StoredRotation::new(unity::mul(rot, lr));
        let name = crate::item_physics::gib::GibName(name.clone());
        let g = crate::events::spawn_with(world, path, at.into(), move |w, e| {
            if let Some(mut tf) = w.get_mut::<crate::entity::Transform>(e) {
                tf.rotation = stored.euler;
            }
            w.entity_mut(e).insert((stored, name));
            if crate::events::is(w, e, "HelicopterDebris") {
                crate::item_physics::gib::debris_server_init(w, e);
            }
        });
        let [x, y, z] = crate::rand::vector3_range(world, "ServerGib.CreateGibs", -1.0, 1.0);
        let Some(g) = g else { continue };
        world.entity_mut(g).insert(crate::item_physics::gib::GibPiece { index: index as u16, group });
        crate::item_physics::launch_spinning(world, g, inherit + n * 3.0, unity::normalized_v(rsf_physics::v3(x, y, z)));
        crate::item_physics::net_position::start_synced(world, g);
    }
    group
}

fn set_locked(world: &mut World, e: Entity, on: bool) {
    flags::set(world, e, ON_FIRE, on);
    flags::set(world, e, LOCKED, on);
}

/// port: LockedByEntCrate.SetLockingEnt
#[crate::probe::hit]
pub fn set_locking_ent(world: &mut World, e: Entity, by: Option<Entity>) {
    world.entity_mut(e).remove::<CrateLock>();
    set_locked(world, e, false);
    if let Some(by) = by {
        let first = crate::rand::range(world, "LockedByEntCrate.SetLockingEnt", 0.0, 1.0);
        let next = crate::determinism::start::time(world) + first;
        world.entity_mut(e).insert(CrateLock { by, next });
        set_locked(world, e, true);
    }
}

/// port: LockedByEntCrate.Think — due ones, every 1 s.
#[crate::probe::hit]
pub fn think(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let due: Vec<(Entity, CrateLock)> =
        with_query::<(Entity, &CrateLock), (), _>(world, |q, w| q.iter(w).filter(|(_, l)| l.next <= now).map(|(e, l)| (e, *l)).collect());
    for (e, l) in due {
        if world.get_entity(l.by).is_err() && flags::has(world, e, LOCKED) {
            set_locking_ent(world, e, None);
        } else {
            world.entity_mut(e).insert(CrateLock { next: l.next + 1.0, ..l });
        }
    }
}
