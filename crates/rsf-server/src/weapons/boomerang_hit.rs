//! `ThrownBoomerangServerProjectile`: the thrown boomerang's fixed step, what it hits, and the item it
//! leaves in the world there.

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::{Hit, Vec3};

use super::boomerang::{owner_item, state, use_up};
use super::boomerang_flight::{Flight, moves_itself};
use super::data::{BoomerangDef, ServerProjectileDef};
use super::flight::{Body, FIXED_DT, PROJECTILE_MASK, hit_entity, set_pose};
use super::world_object::{Parented, create_world_object, euler_of};
use crate::combat::hit::HitInfo;
use crate::deployable::ctx;
use crate::entity::base_misc_port::{creator_entity, set_creator_entity};
use crate::entity::bounds::transform_rotation;
use crate::entity::{Networkable, kill, world_item::WorldItem};
use crate::math::mathf;
use crate::math::unity::{self as u, transform};
use crate::physics::Physics;
use crate::truth::ItemDefinitions;

/// `damageProperties` of boomerang.thrown.entity.prefab.
const DAMAGE_PROPERTIES: &str = "Damage.Throwable";
/// `CreateWorldModel`'s site.
const TORQUE: &str = "ThrownBoomerang.CreateWorldModel";

pub(super) fn projectile(world: &World, e: Entity) -> Option<(ServerProjectileDef, BoomerangDef)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let def = world.get_resource::<crate::combat::data::CombatData>()?.explosives.get(&id)?;
    Some((def.server_projectile?, def.boomerang?))
}

/// port: ServerProjectile.DoMovement — a boomerang's: no swim, no automatic rotation.
#[crate::probe::hit]
pub(super) fn do_movement(world: &mut World, e: Entity, mut b: Body, sp: ServerProjectileDef, def: BoomerangDef, pos: Vec3) {
    b.velocity = u::add_v(b.velocity, super::server_projectile::velocity_step(world, e, &mut b, &sp));
    let distance = u::magnitude(b.velocity) * FIXED_DT;
    world.entity_mut(e).insert(b);
    let direction = u::normalized_v(b.velocity);
    if let Some((h, target)) = do_hit_detection(world, e, pos, direction, distance + sp.scan_range, (sp.radius, def.world_attack_radius)) {
        process_hit(world, e, pos, &h, target);
    } else if moves_itself(world, e) {
        let forward = u::rotate(transform_rotation(world, e), u::FORWARD);
        set_pose(world, e, u::add_v(pos, u::scale_v(forward, distance)), None);
    }
}

fn is_player(world: &World, e: Entity) -> bool {
    world.get::<crate::entity::player::Player>(e).is_some() || ctx::is(world, e, "BasePlayer")
}

fn is_flesh(world: &World, e: Entity) -> bool {
    is_player(world, e) || ctx::is(world, e, "BaseNpc")
}

/// port: ThrownBoomerangServerProjectile.DoHitDetection — players and animals by the wide cast, anything
/// by the narrow one. TODO(exact): `IsShootable` (no ColliderInfo in our colliders).
/// port: ThrownBoomerangServerProjectile.IsAValidHit
#[crate::probe::hit]
fn do_hit_detection(world: &World, e: Entity, pos: Vec3, direction: Vec3, distance: f32, radii: (f32, f32)) -> Option<(Hit, Option<Entity>)> {
    let creator = creator_entity(world, e).map_or(0, |c| ctx::net_id(world, c));
    let trace = |radius: f32| {
        let mut hits = Vec::new();
        world.resource::<Physics>().game().trace_all_unordered(pos, direction, radius, distance, PROJECTILE_MASK, None, &mut hits);
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        hits.into_iter().filter(|h| h.owner == 0 || h.owner != creator).map(|h| (h, hit_entity(world, &h)))
    };
    let sees = |h: &Hit| crate::physics::game_overloads_port::line_of_sight(world, pos, h.point, PROJECTILE_MASK, None);
    trace(radii.0)
        .find(|(h, target)| target.is_some_and(|t| is_flesh(world, t)) && sees(h))
        .or_else(|| trace(radii.1).next())
}

/// port: ServerProjectile.ProcessHit — a boomerang's: `PostDoMove` kills it (`willKill`).
/// port: ThrownBoomerangServerProjectile.PostDoMove
#[crate::probe::hit]
fn process_hit(world: &mut World, e: Entity, pos: Vec3, h: &Hit, target: Option<Entity>) {
    let forward = u::rotate(transform_rotation(world, e), u::FORWARD);
    let at = u::add_v(pos, u::scale_v(forward, mathf::max(0.0, h.distance - 0.1)));
    set_pose(world, e, at, None);
    crate::animal::brain::noise::server_projectile_hit(world, ctx::net_id(world, e), at.into());
    let Some(velocity) = world.get_mut::<Body>(e).map(|mut b| {
        b.moving = false;
        b.velocity
    }) else {
        return;
    };
    on_hit(world, e, h, target, velocity);
    state(world).flights.remove(&e);
    kill::kill(world, e);
}

/// port: ThrownBoomerangServerProjectile.OnHit
/// port: ThrownBoomerangServerProjectile.CalculateDamage
#[crate::probe::hit]
fn on_hit(world: &mut World, e: Entity, h: &Hit, target: Option<Entity>, velocity: Vec3) {
    let Some((_, def)) = projectile(world, e) else { return };
    let Some(mut flight) = state(world).flights.get(&e).cloned() else { return };
    let flesh = target.is_some_and(|t| is_flesh(world, t));
    // TODO(exact): the collider's own material (a raised shield's too): colliders.bin keeps no material names
    let material = if flesh { "Flesh" } else if h.layer == layer::WATER { "Water" } else { "generic" };
    let mut info = HitInfo {
        initiator: creator_entity(world, e),
        weapon: Some(e),
        did_hit: true,
        hit_position_world: h.point,
        hit_normal_world: h.normal,
        hit_material: ctx::pooled(world, material),
        point_start: flight.spawn,
        point_end: h.point,
        damage_types: def.damage,
        damage_properties: Some(DAMAGE_PROPERTIES.to_owned()),
        ..Default::default()
    };
    flight.condition = origin_hit(world, &flight);
    if let Some(t) = target {
        let chain = crate::vehicle::ballista::pose::entity_chain(world, t);
        info.hit_entity = Some(t);
        info.hit_position_local = transform::inverse_transform_point(&chain, h.point);
        info.hit_normal_local = transform::inverse_transform_direction(&chain, h.normal);
        if !flesh {
            for d in &mut info.damage_types.0 {
                *d *= 0.03;
            }
        }
        crate::melee::on_attacked(world, t, &mut info);
    }
    create_world_model(world, e, &info, u::normalized_v(velocity), &flight);
    crate::combat::effects::impact_effect(world, &info, None);
}

/// port: ThrownBoomerang.OnHit — a tenth of the item's condition, and the item leaves the thrower. The
/// condition the world item takes.
#[crate::probe::hit]
fn origin_hit(world: &mut World, flight: &Flight) -> f32 {
    let origin = flight.origin.filter(|&w| world.get_entity(w).is_ok());
    let Some((w, (_, item))) = origin.and_then(|w| Some((w, owner_item(world, w)?))) else {
        return flight.condition;
    };
    let worn = item.condition.map_or(0.0, |c| c.1) * 0.1;
    use_up(world, w, true);
    flight.condition - worn
}

/// port: ThrownBoomerang.CreateWorldModel — `HitBone` is never set, so an entity hit takes the item as
/// its child. TODO(exact): `AddTorque` (the impulse needs the PhysX body's inertia: it falls from rest),
/// and a child's Rigidbody, which vanilla leaves falling while parented; ours stays where it hit.
#[crate::probe::hit]
fn create_world_model(world: &mut World, e: Entity, info: &HitInfo, direction: Vec3, flight: &Flight) {
    let Some((sp, _)) = projectile(world, e) else { return };
    let size = mathf::max(sp.scan_range, sp.radius) / 2.0;
    let name = ctx::prefab(world, e).and_then(|p| p.fields.boomerang.as_ref()?.item.clone());
    let itemid = name.and_then(|n| world.resource::<ItemDefinitions>().by_name(&n).map(|d| d.itemid));
    let Some(item) = itemid.and_then(|id| crate::gather::give::create(world, id, 1)) else { return };
    let target = info.hit_entity.filter(|&t| world.get_entity(t).is_ok());
    let dropped = if let Some(parent) = target {
        let chain = crate::vehicle::ballista::pose::entity_chain(world, parent);
        let local = u::look_rotation(transform::inverse_transform_direction(&chain, u::normalized_v(direction)), Vec3::UP);
        let held = Parented { parent, bone: 0, local_pos: info.hit_position_local, local_rot: transform::store(local) };
        let facing = euler_of(transform::world_rotation(&with_local(chain, &held)));
        create_world_object(world, item, info.hit_position_world, facing, Some(held))
    } else {
        let back = u::scale_v(direction, -1.0);
        let at = u::add_v(info.hit_position_world, u::scale_v(u::scale_v(back, size), 0.3));
        create_world_object(world, item, at, super::world_object::look_euler(back), None)
    };
    let Some(dropped) = dropped else { return };
    crate::rand::range(world, TORQUE, 5.0, 10.0);
    if target.is_none() {
        crate::item_physics::launch(world, dropped, Vec3::ZERO);
    }
    if let Some(mut w) = world.get_mut::<WorldItem>(dropped) {
        if let Some(c) = w.0.condition.as_mut() {
            c.0 = mathf::clamp(flight.condition, 0.0, c.1);
        }
        let (user, reason) = flight.ownership.as_ref().map_or(("", ""), |o| (&o.username, &o.reason));
        w.0.set_ownership(user, reason);
    }
    let owner = crate::deployable::signs::access::owner(world, e);
    crate::entity::state_port::set_owner_id(world, dropped, owner);
    let creator = creator_entity(world, e);
    set_creator_entity(world, dropped, creator);
}

fn with_local(mut chain: Vec<transform::Local>, p: &Parented) -> Vec<transform::Local> {
    chain.push(transform::Local { position: p.local_pos, rotation: p.local_rot, scale: Vec3::ONE });
    chain
}
