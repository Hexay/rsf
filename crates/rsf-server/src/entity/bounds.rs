//! An entity's world-space pose and bounds: `transform.rotation`, `lossyScale`,
//! `WorldSpaceBounds` and the distance helpers vanilla's RPC guards and validation measure with.

use bevy_ecs::prelude::*;
use crate::math::unity::builtins::euler3 as euler;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::player::Player;
use super::saved::Restored;
use super::{Networkable, Transform};
use crate::truth::Prefabs;

#[path = "bounds_eyes.rs"]
mod eyes;
pub use eyes::eye_position_for_player;
use eyes::world_mounted_position;

/// `transform.rotation`: a player's is its seat's, what its parent made of it, or its yaw (view angles are not its rotation).
pub fn rotation_of(world: &World, e: Entity) -> Quat {
    if let Some(p) = world.get::<Player>(e) {
        return crate::vehicle::mount::rider_pose::world_rotation(world, e)
            .or_else(|| crate::parent::rotation::turned(world, p))
            .unwrap_or_else(|| euler(0.0, p.transform_yaw, 0.0));
    }
    transform_rotation(world, e)
}

/// A non-player's `transform.rotation`: its `StoredRotation` while it stands, a restored root's
/// stored `Quaternion.Euler` (`RestoredEuler`), else `Quaternion.Euler` of the networked angles.
pub fn transform_rotation(world: &World, e: Entity) -> Quat {
    world.get::<Transform>(e).map_or(Quat::IDENTITY, |t| {
        held_rotation(world, e).unwrap_or_else(|| euler(t.rotation.x, t.rotation.y, t.rotation.z))
    })
}

/// [`transform_rotation`] when it is the quaternion the transform already stored (`StoredRotation`
/// or `RestoredEuler`): storing it again is not idempotent.
pub fn held_rotation(world: &World, e: Entity) -> Option<Quat> {
    let t = world.get::<Transform>(e)?;
    match (world.get::<StoredRotation>(e), world.get::<RestoredEuler>(e)) {
        (Some(s), _) if s.euler == t.rotation => Some(s.q),
        (_, Some(r)) if r.euler == t.rotation => Some(crate::math::unity::transform::store(euler(r.raw.x, r.raw.y, r.raw.z))),
        _ => None,
    }
}

/// [`rotation_of`] before a restored root's store: what the physics library's Instantiate takes
/// (it store-normalises itself; a second store is not idempotent).
pub fn instantiate_rotation(world: &World, e: Entity) -> Quat {
    match (world.get::<RestoredEuler>(e), world.get::<Transform>(e)) {
        (Some(r), Some(t)) if r.euler == t.rotation && world.get::<StoredRotation>(e).is_none_or(|s| s.euler != t.rotation) => {
            euler(r.raw.x, r.raw.y, r.raw.z)
        }
        _ => rotation_of(world, e),
    }
}

/// A save record's root (SaveRestore.Load `CreateEntity(…, Quaternion.Euler(rot))`, then
/// BaseEntity.Load's `localRotation`): the Transform holds the Euler of `raw` (the record's angles)
/// store-normalised; `euler` is what `Transform.rotation` showed then (`entity::saved::load_rotation`).
/// Stands while it still does.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct RestoredEuler {
    pub raw: crate::math::Vec3,
    pub euler: crate::math::Vec3,
}

/// The quaternion Unity's transform kept when it was assigned one (`CreateEntity` with a
/// `LookRotation`): its Euler round trip is off by ulps, which moves contacts on it. Stands while
/// `Transform.rotation` still holds its `eulerAngles`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct StoredRotation {
    pub q: Quat,
    pub euler: crate::math::Vec3,
}

impl StoredRotation {
    pub fn new(q: Quat) -> Self {
        let q = crate::math::unity::transform::store(q);
        StoredRotation { q, euler: crate::math::unity::euler_angles(q).into() }
    }
}

/// A parented entity whose `Transform` still holds its world pose (a seed planted in a planter, a deployed lock).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct WorldTransform;

/// `transform.localScale` set at spawn (ResourceEntity/BushEntity `InitShared`: the decor scale);
/// not networked (`networkEntityScale` is off for them).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct EntityScale(pub PVec3);

/// `BaseEntity.networkEntityScale` set at runtime (DeepSeaManager.NetworkTreesScale): the network
/// save carries `localScale`.
#[derive(Component, Debug, Clone, Copy)]
pub struct NetworkEntityScale;

/// `transform.lossyScale`. TODO(exact): a parented entity without an [`EntityScale`] has its [`local_scale`].
pub fn scale_of(world: &World, e: Entity) -> PVec3 {
    let parented = world.get::<EntityScale>(e).and_then(|_| crate::children::parenting::world_pose(world, e));
    match parented {
        Some((_, q)) => rsf_physics::math::lossy::lossy_scale(crate::children::parenting::scale_levels(world, e), q),
        None => local_scale(world, e),
    }
}

/// `transform.localScale`: its spawn scale or `SetParent`'s, the saved `baseEntity.scale`, else its prefab root's.
pub fn local_scale(world: &World, e: Entity) -> PVec3 {
    if let Some(EntityScale(s)) = world.get::<EntityScale>(e) {
        return *s;
    }
    world
        .get::<Restored>(e)
        .and_then(|r| r.0.base_entity.as_deref())
        .map(|b| b.scale.clone())
        .filter(|s| s.x != 0.0 || s.y != 0.0 || s.z != 0.0)
        .map_or_else(|| world.get::<Networkable>(e).map_or(PVec3::ONE, |n| prefab_scale(world, n.prefab_id)), |s| rsf_physics::v3(s.x, s.y, s.z))
}

/// The prefab root's `localScale`, which `Instantiate` keeps (one without a library).
pub fn prefab_scale(world: &World, prefab: u32) -> PVec3 {
    world.get_resource::<crate::physics::Physics>().map_or(PVec3::ONE, |p| p.library.root_scale(prefab))
}

/// port: BaseEntity.WorldSpaceBounds — `OBB(position, lossyScale, rotation, bounds)`; `None`
/// for a prefab the truth dump has no bounds for. BasePlayer's override: a sleeper's box is
/// half height.
#[crate::probe::hit]
pub fn world_bounds(world: &World, e: Entity) -> Option<Obb> {
    let net = world.get::<Networkable>(e)?;
    world.get::<Transform>(e)?;
    let mut b = world.resource::<Prefabs>().get(net.prefab_id)?.bounds?;
    if world.get::<Player>(e).is_some_and(|p| p.has(super::player::flags::SLEEPING)) {
        b.center.y /= 2.0;
        b.extents.y /= 2.0;
    }
    if let Some(sized) = world.get::<super::saved::Restored>(e).and_then(|r| crate::vehicle::player_boat::bounds(r.0.player_boat.as_deref()?)) {
        b = sized;
    }
    let (pos, rot) = world_frame(world, e);
    Some(Obb::new(pos, scale_of(world, e), rot, b))
}

/// The entity's parent (`children::parent_of`: slot, spawned template child or save record).
pub fn parent_entity(world: &World, e: Entity) -> Option<Entity> {
    crate::children::parent_of(world, e).filter(|&p| p != e)
}

/// One level of `world_frame`: the entity's pose in its parent's frame and that parent; a root's
/// pose is the world one. A restored child's `Transform` is local; a spawned child (`Parented`)
/// keeps its world pose in `Transform` and its local one in the component — off a bone, through
/// the bone's rest pose when a plugin's SetParent knew it (`BonePose`), else the world pose as it is.
fn level(world: &World, e: Entity) -> (PVec3, Quat, Option<Entity>) {
    let own = (world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into()), rotation_of(world, e));
    if let Some(p) = world.get::<crate::weapons::world_object::Parented>(e) {
        let bone = world.get::<crate::children::parenting::BonePose>(e).map(|b| b.0);
        return match bone {
            _ if p.bone == 0 => (p.local_pos, p.local_rot, Some(p.parent)),
            Some(b) => (b.pos + b.rot.rotate(p.local_pos), b.rot.mul_native(p.local_rot), Some(p.parent)),
            None => (own.0, own.1, None),
        };
    }
    if world.get::<WorldTransform>(e).is_some() {
        return (own.0, own.1, None);
    }
    let parent = parent_entity(world, e).or_else(|| holder(world, e)).filter(|&p| world.get::<Transform>(p).is_some());
    (own.0, own.1, parent)
}

/// The player a held entity is parented to. Gotcha: the server's player has no model, so every bone is its root.
fn holder(world: &World, e: Entity) -> Option<Entity> {
    super::held::owner_player(world, e).filter(|&p| world.get::<Player>(p).is_some())
}

/// `transform.position` / `rotation` in world space, through the parent chain.
pub fn world_frame(world: &World, e: Entity) -> (PVec3, Quat) {
    let (mut pos, mut rot) = (PVec3::ZERO, Quat::IDENTITY);
    let mut at = e;
    for _ in 0..8 {
        let (lp, lq, parent) = level(world, at);
        (pos, rot) = (lp + lq.rotate(pos), lq.mul_native(rot));
        match parent {
            Some(p) => at = p,
            None => break,
        }
    }
    (pos, rot)
}

/// port: BaseEntity.Distance(Vector3) — to the closest point of the world bounds.
#[crate::probe::hit]
pub fn distance(world: &World, e: Entity, p: PVec3) -> f32 {
    match world_bounds(world, e) {
        Some(obb) => obb.distance(p),
        None => {
            position(world, e).map_or(f32::MAX, |c| crate::entity::tick_history::magnitude(p - c))
        }
    }
}

/// port: BaseEntity.ClosestPoint(Vector3)
#[crate::probe::hit]
pub fn closest_point(world: &World, e: Entity, p: PVec3) -> PVec3 {
    match world_bounds(world, e) {
        Some(obb) => obb.closest_point(p),
        None => position(world, e).unwrap_or(p),
    }
}

/// port: BaseEntity.CenterPoint — the world bounds' centre.
#[crate::probe::hit]
pub fn center_point(world: &World, e: Entity) -> PVec3 {
    world_bounds(world, e)
        .map(|o| o.position)
        .or_else(|| position(world, e))
        .unwrap_or_default()
}

/// port: BaseEntity.AntiHackPadding and its overrides.
#[crate::probe::hit]
pub fn antihack_padding(world: &World, e: Entity) -> f32 {
    if let Some(p) = world.get::<Player>(e) {
        // port: BasePlayer.AntiHackPadding — a mounted player's is its seat's
        if let Some(m) = world.get::<crate::vehicle::mount::Mounted>(e).filter(|m| world.get_entity(m.seat).is_ok()) {
            return antihack_padding(world, m.seat);
        }
        return if p.has(super::player::flags::SLEEPING) {
            0.6
        } else {
            0.1
        };
    }
    let is = |t: &str| {
        world
            .get::<Networkable>(e)
            .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
            .is_some_and(|p| p.is(t))
    };
    if is("Chandelier") {
        crate::deployable::electric::chandelier_length(world, e) + 0.25
    } else if is("ServerGib") {
        3.0
    } else if is("Door") || is("BaseLock") || is("SurveyCrater") || is("BaseNPC2") {
        2.0
    } else if is("ResourceEntity") || is("BaseChair") || is("BuildingBlock") || is("DoorCloser") || is("NaturalBeehive") {
        1.0
    } else if is("PlayerCorpse") {
        0.9
    } else if is("Shield") {
        let bot = super::held::owner_player(world, e)
            .and_then(|o| world.get::<Player>(o))
            .is_some_and(|p| p.userid < 10_000_000);
        if bot { 3.0 } else { 0.75 }
    } else {
        0.1
    }
}

/// port: BaseEntity.AntiHackVelocity and its constant overrides; BaseMountable's is its parent's.
/// port: BasePlayer.AntiHackVelocity (`GetMaxSpeed`: running, no clothing or modifiers; 0 asleep)
#[crate::probe::hit]
pub fn antihack_velocity(world: &World, e: Entity) -> f32 {
    match super::player_flags::get(world, e) {
        Some(f) if f & super::player::flags::SLEEPING != 0 => return 0.0,
        Some(_) => {
            let seat = world.get::<crate::vehicle::mount::Mounted>(e).map(|m| m.seat).filter(|&s| world.get_entity(s).is_ok());
            return seat.map_or(5.5, |s| antihack_velocity(world, s));
        }
        None => {}
    }
    if let Some(v) = crate::vehicle::antihack_velocity::of(world, e) {
        return v;
    }
    let is = |t: &str| {
        world
            .get::<Networkable>(e)
            .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
            .is_some_and(|p| p.is(t))
    };
    // TODO(exact): BaseNpc Stats.Speed, PlayerBoat's adjustedVelocityMax and Drone's body speed fall through to 0
    if is("BaseNPC2") {
        10.0
    } else if is("PatrolHelicopter") {
        100.0
    } else if is("BaseHelicopter") || is("BasicCar") {
        50.0
    } else if is("PlayerBoat") || is("Drone") {
        0.0
    } else if is("Tugboat") {
        15.0
    } else if is("BaseBoat") {
        25.0
    } else if is("VineMountable") {
        crate::vehicle::vine::ride::antihack_velocity(world, e)
    } else if is("ZiplineMountable") {
        crate::vehicle::zipline::ride::antihack_velocity(world, e)
    } else if is("Parachute") {
        13.5
    } else if is("BaseSubmarine") {
        10.0
    } else if is("CargoShip") {
        8.0
    } else if is("CargoShipContainer") {
        1.0
    } else if is("BaseMountable") {
        super::networkable_port::get_parent_entity(world, e).map_or(0.0, |p| antihack_velocity(world, p))
    } else {
        0.0
    }
}

/// `PlayerEyes.EyeOffset`.
pub const EYE_OFFSET: PVec3 = rsf_physics::v3(0.0, 1.5, 0.0);

crate::probe::inventory::submit! {
    crate::watch::Static { path: "PlayerEyes.EyeOffset", read: |_| crate::probe::V::from(EYE_OFFSET), set: None }
}

/// `PlayerEyes.position`: mounted, the seat's eye; else `pos + rotation × (EyeOffset +
/// viewOffset)`.
pub fn eyes_position(world: &World, player: Entity) -> PVec3 {
    if let Some(eye) = world_mounted_position(world, player) {
        return eye;
    }
    let pos = position(world, player).unwrap_or_default();
    pos + rotation_of(world, player).rotate(EYE_OFFSET + super::player_eyes::view_offset(world, player))
}

/// `IsPlayerVisibleToUs`' eye: `eyes.worldStandingPosition` (`pos + EyeOffset`, unrotated, unlike
/// `eyes.position`), `+ DuckOffset` ducked, `+ CrawlOffset` crawling.
/// Mounted: `worldMountedPosition`.
pub fn world_eye_position(world: &World, player: Entity) -> PVec3 {
    use super::player_consts::model_flags::{CRAWLING, DUCKED};
    if let Some(eye) = world_mounted_position(world, player) {
        return eye;
    }
    let flags = world.get::<Player>(player).map_or(0, |p| p.model_state.flags);
    let standing = position(world, player).unwrap_or_default() + EYE_OFFSET;
    if flags & DUCKED != 0 {
        standing + rsf_physics::v3(0.0, -0.6, 0.0)
    } else if flags & CRAWLING != 0 {
        standing + rsf_physics::v3(0.0, -1.15, 0.175)
    } else {
        standing
    }
}

/// `PlayerEyes.center`: `pos + up × lerp(0.9, 0.55, ducking)` (`BasePlayer.GetOffset`).
pub fn eyes_center(world: &World, player: Entity) -> PVec3 {
    let duck = world
        .get::<Player>(player)
        .map_or(0.0, |p| p.model_state.ducking);
    let y = 0.9 + (0.55 - 0.9) * duck;
    let pos = position(world, player).unwrap_or_default();
    pos + rotation_of(world, player).rotate(rsf_physics::v3(0.0, y, 0.0))
}

pub fn position(world: &World, e: Entity) -> Option<PVec3> {
    world.get::<Transform>(e).map(|t| t.position.into())
}

/// `e`'s pose in its parent's frame and that parent (see `level`).
pub fn local_frame(world: &World, e: Entity) -> (PVec3, Quat, Option<Entity>) {
    level(world, e)
}
