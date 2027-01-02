//! `ThrownWeapon` (satchel charge, C4, grenades): `DoThrow` (the deployed prefab flies with the
//! throw velocity) and `DoDrop` (placed: stuck to a building part within 1.5 m, else dropped),
//! the predicted-throw reply `Client_ThrowResult`, and the spent item.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;
use rsf_plugins::Hook;

use super::explosive::{self, Explosive, stick};
use super::flight::Body;
use super::tumble::{DO_THROW_IMPL, throw_tag, tumble};
use super::world_object::look_euler;
use crate::entity::attack::{has_attack_cooldown, start_attack_cooldown};
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc::{client_rpc, rpc_to_group, vector_arg};
use crate::entity::{NetId, NetIndex, Networkable, Transform, estimated, network, spawn};
use crate::guns::eye::validate_eye_pos;
use crate::guns::verify::short_name;
use crate::net::Outbox;
use crate::plugins::action_hooks::explosive as explosive_hook;
use crate::physics::Physics;
use crate::rand;
use crate::truth::weapon::ThrownFields;
use crate::truth::{Prefabs, StringPool};

/// `ThrownWeapon` RPCs.
pub const DO_THROW: u32 = 1_974_840_882;
pub const DO_DROP: u32 = 1_513_023_343;
/// `DoDrop`'s stick probe: radius, reach, mask.
const STICK_RADIUS: f32 = 0.05;
const STICK_DISTANCE: f32 = 1.5;
const STICK_MASK: i32 = 1_237_003_025;

pub(super) fn v3(r: &mut NetReader) -> Result<PVec3, NetError> {
    Ok(rsf_physics::v3(r.f32()?, r.f32()?, r.f32()?))
}

pub fn thrown_fields(world: &World, w: Entity) -> Option<ThrownFields> {
    let id = world.get::<Networkable>(w)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.weapon.thrown.clone()
}

fn owner_item_amount(world: &World, w: Entity) -> i32 {
    let uid = world.get::<Held>(w).map_or(0, |h| h.item_uid);
    owner_player(world, w)
        .and_then(|p| world.get::<PlayerInventory>(p))
        .and_then(|i| i.containers.item(uid))
        .map_or(0, |i| i.amount)
}

/// port: ThrownWeapon.DoValidationChecks — finite direction and scale; a mounted or parented
/// thrower's eye is its `eyes.position`, anyone else's must pass `ValidateEyePos`; then
/// `canThrowUnderwater` and `canThrowFromHelicopter`. The eye to throw from, `None` refused.
#[crate::probe::hit]
fn validation_checks(world: &World, player: Entity, w: Entity, f: &ThrownFields, eye: PVec3, dir: PVec3, scale: f32) -> Option<PVec3> {
    if !dir.is_finite() || !scale.is_finite() {
        return None;
    }
    let eye = if crate::entity::player_flags::is_mounted(world, player) || crate::entity::bounds::parent_entity(world, player).is_some() {
        crate::entity::bounds::eyes_position(world, player)
    } else if validate_eye_pos(world, player, &short_name(world, w), eye, true) {
        eye
    } else {
        return None;
    };
    if !f.can_throw_underwater && crate::entity::player_move::is_head_underwater(world, player) {
        return None;
    }
    if !f.can_throw_from_helicopter && is_in_a_helicopter(world, player) {
        return None;
    }
    Some(eye)
}

/// port: BasePlayer.IsInAHelicopter — its mounted vehicle or its parent is a `BaseHelicopter`.
#[crate::probe::hit]
fn is_in_a_helicopter(world: &World, player: Entity) -> bool {
    let heli = |e: Entity| {
        world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("BaseHelicopter"))
    };
    crate::entity::player_flags::get_mounted_vehicle(world, player).is_some_and(heli)
        || crate::entity::bounds::parent_entity(world, player).is_some_and(heli)
}

/// port: ThrownWeapon.DoThrow (guard `IsActiveItem`) — args eye position, direction, throw scale
/// (clamped 0..1), throw id; a read failure kicks "RPC Error in DoThrow".
#[crate::probe::hit]
pub fn do_throw(world: &mut World, player: Entity, w: Entity, args: &[u8]) -> Result<(), NetError> {
    let mut r = NetReader::new(args);
    let eye = v3(&mut r)?;
    let dir = normalized(v3(&mut r)?);
    let scale = r.f32()?.clamp(0.0, 1.0);
    let id = r.u32()?;
    let Some(f) = thrown_fields(world, w) else {
        return Ok(());
    };
    let checked = if owner_item_amount(world, w) <= 0 || has_attack_cooldown(world, w) {
        None
    } else {
        validation_checks(world, player, w, &f, eye, dir, scale)
    };
    let Some(eye) = checked else {
        send_throw_result(world, player, id, None);
        return Ok(());
    };
    let inherited = PVec3::ZERO;
    let velocity = inherited
        + dir * f.max_throw_velocity * scale
        + estimated::get(world, player).velocity * 0.5;
    let thrown = do_throw_impl(world, player, w, &f, eye, dir, velocity, (id, throw_tag(args)));
    explosive_hook(world, Hook::OnExplosiveThrown, player, thrown, w);
    if thrown.is_none() {
        send_throw_result(world, player, id, None);
    } else {
        use_item_amount(world, w, 1);
    }
    Ok(())
}

/// port: ThrownWeapon.DoThrowImpl — the deployed prefab at the eyes facing back along the throw
/// (`overrideAngle` when set), its velocity, spawned (with the throw result first for a
/// predicted throw), the creator, then the attack cooldown. `throw` = its id and [`throw_tag`].
#[allow(clippy::too_many_arguments)]
#[crate::probe::hit]
fn do_throw_impl(world: &mut World, player: Entity, w: Entity, f: &ThrownFields, eye: PVec3, dir: PVec3, velocity: PVec3, throw: (u32, u64)) -> Option<Entity> {
    let [ax, ay, az] = f.override_angle;
    let facing = if [ax, ay, az] == [0.0; 3] {
        look_euler(dir * -1.0)
    } else {
        look_euler(rsf_physics::v3(ax, ay, az))
    };
    let e = create(world, f.prefab_to_throw.as_deref()?, eye, facing, velocity, Some(player))?;
    let spin = rand::with_scope(world, Some(throw.1), |world| {
        tumble(world, e, f, velocity, |w| rand::range(w, DO_THROW_IMPL, -1.0, 1.0))
    });
    spawn_thrown(world, e, player, throw.0, spin);
    crate::deployable::media::recorder::set_up_thrown_weapon(world, w, e);
    start_attack_cooldown(world, w, Some(player), f.repeat_delay);
    Some(e)
}

/// `GameManager.CreateEntity(path, pos, rot)` of a deployed grenade with `creatorEntity` and the velocity;
/// not yet spawned. A prefab without `PositionTickFixedTime` (a cassette recorder; not a
/// `TimedExplosive`) gets `ServerInit`'s `InvokeRandomized` position tick, stamped `Time.time`;
/// its body's steps only mark it changed (`flight::moved`); its first contact sticks it
/// (`deployable::media::recorder`).
pub(crate) fn create(world: &mut World, path: &str, pos: PVec3, rot: PVec3, velocity: PVec3, creator: Option<Entity>) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(path)?;
    let e = spawn::create_prefab(world, prefab, pos.into(), rot.into(), crate::math::Vec3::new(1.0, 1.0, 1.0))?;
    let info = world.resource::<Prefabs>().get(prefab);
    let explosive = info.is_some_and(|p| p.is("TimedExplosive"));
    let invoked = info.and_then(|p| p.position_tick).is_some_and(|(_, fixed)| !fixed);
    if explosive {
        world.entity_mut(e).insert(Explosive::new(creator));
    }
    let body = Body::new(world, e, velocity);
    world.entity_mut(e).insert(body);
    #[cfg(feature = "physx")]
    crate::item_physics::physx::thrown::launch(world, e, velocity, PVec3::ZERO);
    if invoked {
        crate::item_physics::net_position::start_synced(world, e);
    }
    Some(e)
}

/// port: ThrownWeapon.SpawnThrownEntity — a predicted throw (id ≠ 0) names its thrower and gets
/// `Client_ThrowResult` before `Spawn` (ServerInit: an explosive's fuse, any other entity's whole
/// chain, e.g. a recorder's `StorageContainer` inventory; then the snapshot). `spin`: [`tumble`]'s.
#[crate::probe::hit]
pub(crate) fn spawn_thrown(world: &mut World, e: Entity, player: Entity, throw_id: u32, spin: PVec3) {
    if throw_id != 0 {
        if let Some(mut x) = world.get_mut::<Explosive>(e) {
            x.predicted_thrower = Some(player);
        }
        send_throw_result(world, player, throw_id, Some((e, spin)));
    }
    if world.get::<Explosive>(e).is_some() {
        explosive::server_init(world, e);
    } else {
        crate::lifecycle::server_init(world, e);
    }
    network::send_network_update_immediate(world, e);
}

/// port: ThrownWeapon.SendThrowResult — `Client_ThrowResult(throwID, net id, position, velocity,
/// angular velocity)` to the thrower; zeros for a refused throw.
#[crate::probe::hit]
fn send_throw_result(world: &mut World, player: Entity, throw_id: u32, thrown: Option<(Entity, PVec3)>) {
    if throw_id == 0 {
        return;
    }
    let (e, spin) = (thrown.map(|t| t.0), thrown.map_or(PVec3::ZERO, |t| t.1));
    let (Some(conn), Some(pid)) = (
        world.get::<crate::entity::player::Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) else {
        return;
    };
    let id = e.and_then(|e| world.get::<Networkable>(e)).map_or(0, |n| n.id.0);
    let pos = e
        .filter(|_| id != 0)
        .and_then(|e| world.get::<Transform>(e))
        .map_or(crate::math::Vec3::ZERO, |t| t.position);
    let vel = e.and_then(|e| world.get::<Body>(e)).map_or(PVec3::ZERO, |b| b.velocity);
    let mut args = throw_id.to_le_bytes().to_vec();
    args.extend(id.to_le_bytes());
    args.extend(vector_arg(pos));
    args.extend(vector_arg(vel.into()));
    args.extend(vector_arg(spin.into()));
    let name = world.resource::<StringPool>().get("Client_ThrowResult");
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, pid, name, args);
}

/// port: ThrownWeapon.DoDrop (guard `IsActiveItem`) — args eye position, direction, throw id: a
/// sphere probe 1.5 m ahead sticks an explosive to a building part it meets (`onlyDamageParent`
/// on), anything else drops with the direction as its velocity.
#[crate::probe::hit]
pub fn do_drop(world: &mut World, player: Entity, w: Entity, args: &[u8]) -> Result<(), NetError> {
    let mut r = NetReader::new(args);
    let eye = v3(&mut r)?;
    let dir = normalized(v3(&mut r)?);
    let id = r.u32()?;
    let Some(f) = thrown_fields(world, w) else {
        return Ok(());
    };
    let checked = if owner_item_amount(world, w) <= 0 || has_attack_cooldown(world, w) {
        None
    } else {
        validation_checks(world, player, w, &f, eye, dir, 1.0)
    };
    let Some(eye) = checked else {
        send_throw_result(world, player, id, None);
        return Ok(());
    };
    let Some(e) = f.prefab_to_throw.as_deref().and_then(|p| create(world, p, eye, look_euler(PVec3::UP), dir, Some(player))) else {
        send_throw_result(world, player, id, None);
        return Ok(());
    };
    if f.can_stick && let Some((target, point, normal, collider)) = stick_probe(world, eye, dir) {
        if let Some(mut x) = world.get_mut::<Explosive>(e) {
            x.only_damage_parent = true;
        }
        let c = crate::children::bone_id::HitCollider::of(world, collider);
        stick::do_stick(world, e, point, normal, target, c);
    }
    spawn_thrown(world, e, player, id, PVec3::ZERO);
    crate::deployable::media::recorder::set_up_thrown_weapon(world, w, e);
    start_attack_cooldown(world, w, Some(player), f.repeat_delay);
    explosive_hook(world, Hook::OnExplosiveDropped, player, Some(e), w);
    use_item_amount(world, w, 1);
    Ok(())
}

/// The `StabilityEntity` a 5 cm sphere cast from the eyes meets within 1.5 m.
fn stick_probe(world: &World, eye: PVec3, dir: PVec3) -> Option<(Entity, PVec3, PVec3, rsf_physics::ColliderRef)> {
    let filter = rsf_physics::QueryFilter::mask(STICK_MASK);
    let phys = world.resource::<Physics>();
    let h = phys.world.spherecast(eye, dir, STICK_RADIUS, STICK_DISTANCE, &filter)?;
    let e = world.resource::<NetIndex>().0.get(&NetId(h.owner)).copied()?;
    let stability = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("StabilityEntity"));
    stability.then_some((e, h.point, h.normal, h.collider))
}

/// port: HeldEntity.UseItemAmount — the owner item loses `n`; spent, the weapon announces
/// `Client_OnPreDestroyViaItemSpent` and goes with its item (`DestroyThis`). No ownership shares.
#[crate::probe::hit]
pub(crate) fn use_item_amount(world: &mut World, w: Entity, n: i32) {
    let (Some(player), Some(uid)) = (owner_player(world, w), world.get::<Held>(w).map(|h| h.item_uid)) else {
        return;
    };
    let n = crate::plugins::item_hooks::item_use(world, player, uid, n);
    let spent = {
        let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
            return;
        };
        let Some((c, i)) = inv.containers.find(uid) else {
            return;
        };
        inv.containers.0[c].dirty = true;
        inv.containers.0[c].items[i].amount -= n;
        inv.containers.0[c].items[i].amount <= 0
    };
    if spent {
        let name = world.resource::<StringPool>().get("Client_OnPreDestroyViaItemSpent");
        rpc_to_group(world, w, name, Vec::new());
        crate::item::removes::remove_player_item(world, player, uid);
    }
}
