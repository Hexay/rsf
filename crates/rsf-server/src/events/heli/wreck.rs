//! The heli wreck's crates (`LockedByEntCrate`): locked and burning while the fireball spawned
//! on each lives; its 1 s `Think` unlocks the crate once the fireball is gone.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LockedByEntCrate};

use crate::base::flags::{self, LOCKED, ON_FIRE};
use crate::entity::bounds::StoredRotation;
use crate::entity::net_cached::with_query;
use crate::entity::{NetId, NetIndex, Networkable};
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
        crate::entity::colliders::rebuild_colliders(world, g);
        crate::item_physics::launch_spinning(world, g, inherit + n * 3.0, unity::normalized_v(rsf_physics::v3(x, y, z)));
        crate::item_physics::net_position::start_synced(world, g);
    }
    group
}

/// The crates one `OnDied` (`PatrolHelicopter`'s and `BradleyAPC`'s are the same code) drops.
pub struct CrateDrop {
    /// The dying type's draw site.
    pub site: &'static str,
    pub died: Entity,
    pub path: String,
    pub fireball: Option<u32>,
    /// The wreck's velocity.
    pub inherit: PVec3,
    /// The wreck's gibs, which the crates ignore.
    pub gibs: u32,
}

impl CrateDrop {
    /// A crate 2–3 m out from 1.5 m over `from` along `dir`, facing it, given a Rigidbody
    /// (`physx::kinds::Kind::Crate`) flung 1–3 m/s along `dir`; its locking fireball burns on it.
    pub fn drop(&self, world: &mut World, from: PVec3, dir: PVec3) {
        let at = from + rsf_physics::v3(0.0, 1.5, 0.0) + dir * crate::rand::range(world, self.site, 2.0, 3.0);
        // its SpawnLoot's draws are OnDied's too: the speed and the spin come after them
        let c = crate::rand::with_nested(world, self.site, |w| spawn_rotated(w, &self.path, at, unity::look_rotation(dir, PVec3::UP)));
        let v = self.inherit + dir * crate::rand::range(world, self.site, 1.0, 3.0);
        let [x, y, z] = crate::rand::vector3_range(world, self.site, -1.75, 1.75);
        let Some(c) = c else { return };
        world.entity_mut(c).insert(crate::item_physics::gib::IgnoresGibs(self.gibs));
        crate::entity::colliders::rebuild_colliders(world, c);
        crate::item_physics::launch_spinning(world, c, v, rsf_physics::v3(x, y, z));
        crate::item_physics::net_position::start_synced(world, c);
        let lock = self.fireball.and_then(|id| crate::weapons::fireball::spawn_on(world, id, c));
        set_locking_ent(world, c, lock);
        crate::plugins::combat_hooks::crate_spawned(world, self.died, c);
    }
}

/// Every locking fireball's `Transform` after its falling crate's, moved ones ticking
/// (`transform.hasChanged` is the hierarchy's).
pub fn carry_locking_ents(world: &mut World) {
    let locks: Vec<Entity> = with_query::<&CrateLock, (), _>(world, |q, w| q.iter(w).map(|l| l.by).collect());
    for by in locks {
        let Some((pos, rot)) = crate::children::parenting::world_pose(world, by) else { continue };
        let euler: crate::math::Vec3 = unity::euler_angles(rot).into();
        let still = world.get::<crate::entity::Transform>(by).is_none_or(|t| t.position == pos.into() && t.rotation == euler);
        if !still {
            crate::children::parenting::set_pose(world, by, pos, rot);
            crate::item_physics::net_position::mark_changed(world, by);
        }
    }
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

/// port: LockedByEntCrate.Save — disk only: the locking entity while it lives.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let by = world.get::<CrateLock>(e).and_then(|l| world.get::<Networkable>(l.by)).map(|n| n.id.0);
    if let Some(id) = by {
        msg.locked_by_ent_crate = Some(Box::new(LockedByEntCrate { locking_ent_id: NetworkableId(id) }));
    }
}

/// port: LockedByEntCrate.Load — a locking entity the save lacks (a fireball) unlocks the crate.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, rec: &ProtoEntity) {
    let Some(id) = rec.locked_by_ent_crate.as_ref().map(|l| l.locking_ent_id.0).filter(|&id| id != 0) else { return };
    let by = world.resource::<NetIndex>().0.get(&NetId(id)).copied();
    set_locking_ent(world, e, by);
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
