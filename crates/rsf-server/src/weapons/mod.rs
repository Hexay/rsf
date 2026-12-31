//! Weapons beyond guns and swings (docs/server/COMBAT.md): bows (`bow`; their shots are guns'),
//! melee throws (`throw`) and the spent projectile left in the world (`world_projectile`),
//! thrown and dropped explosives (`thrown`), the rocket launcher (`launcher`), and the
//! explosives themselves (`explosive`, flying by `flight`).

pub mod body_pins;
pub mod boomerang;
pub mod boomerang_flight;
mod boomerang_hit;
pub mod bow;
pub mod chainsaw;
pub mod chainsaw_state_port;
pub mod data;
pub mod easter_basket;
pub mod effects;
pub mod explosive;
pub mod fire_pins;
pub mod fireball;
pub mod fishing;
pub mod flight;
pub mod flamethrower;
pub mod handcuff_victim;
pub mod handcuffs;
pub mod prisoner_hood;
pub mod restrained;
pub mod instant_camera;
pub mod jackhammer;
pub mod launcher;
pub mod map_images;
pub mod metal_detector;
pub mod radius_damage;
pub mod server_projectile;
pub mod server_projectile_port;
mod box_sweep;
mod fuel_back;
mod start_contact;
pub mod throw;
pub mod thrown;
mod tools;
pub mod tumble;
mod vector_fields;
pub mod world_object;
pub mod world_projectile;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::rpc_server::RpcError;
use crate::entity::{NetworkDirty, Networkable};
use crate::melee::is_active_item;
use crate::truth::Prefabs;
use world_object::{Parented, flags};

fn prefab_is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

fn active(world: &World, player: Entity, w: Entity, name: &str) -> bool {
    let ok = is_active_item(world, player, w);
    if !ok {
        tracing::debug!(target: "rsf_server::validate", "{name}: IsActiveItem failed");
    }
    ok
}

/// The `OnRpcMessage` of `BowWeapon`, `BaseMelee` (CLProject), `ThrownWeapon`, `BaseLauncher`,
/// `FlameThrower` and `DudTimedExplosive`; `false` when not theirs. Handler failures kick "RPC Error in <name>".
pub fn on_weapon_rpc(
    world: &mut World,
    player: Entity,
    target: Entity,
    msg: &RpcMessage,
) -> Result<bool, RpcError> {
    let is = |t: &str| prefab_is(world, target, t);
    match msg.name_id {
        bow::BOW_RELOAD if is("BowWeapon") => {
            if active(world, player, target, "BowReload") {
                bow::bow_reload(world, target);
            }
        }
        crate::guns::CL_PROJECT if is("BaseMelee") => {
            if active(world, player, target, "CLProject") {
                throw::cl_project(world, player, target, &msg.args)
                    .map_err(|_| RpcError::InHandler("CLProject"))?;
            }
        }
        thrown::DO_THROW if is("ThrownWeapon") => {
            if active(world, player, target, "DoThrow") {
                thrown::do_throw(world, player, target, &msg.args)
                    .map_err(|_| RpcError::InHandler("DoThrow"))?;
            }
        }
        thrown::DO_DROP if is("ThrownWeapon") => {
            if active(world, player, target, "DoDrop") {
                thrown::do_drop(world, player, target, &msg.args)
                    .map_err(|_| RpcError::InHandler("DoDrop"))?;
            }
        }
        map_images::IMAGE_UPDATE if is("MapEntity") => map_images::image_update(world, player, target, msg)?,
        launcher::SV_LAUNCH if is("BaseLauncher") => {
            if active(world, player, target, "SV_Launch") {
                launcher::sv_launch(world, player, target, &msg.args)
                    .map_err(|_| RpcError::InHandler("SV_Launch"))?;
            }
        }
        easter_basket::THROW_EGG if is("EasterBasket") => {
            if active(world, player, target, "ThrowEgg") {
                easter_basket::throw_egg(world, player, target, &msg.args)
                    .map_err(|_| RpcError::InHandler("ThrowEgg"))?;
            }
        }
        flamethrower::SET_FIRING | flamethrower::DO_RELOAD | flamethrower::TOGGLE_PILOT_LIGHT if is("FlameThrower") => {
            if active(world, player, target, "FlameThrower") {
                flamethrower::on_rpc(world, target, msg)?;
            }
        }
        chainsaw::DO_RELOAD | chainsaw::SET_ATTACKING | chainsaw::START_ENGINE | chainsaw::STOP_ENGINE if is("Chainsaw") => {
            if active(world, player, target, "Chainsaw") {
                chainsaw::on_rpc(world, target, msg)?;
            }
        }
        jackhammer::SERVER_SET_ENGINE_STATUS if is("Jackhammer") => {
            jackhammer::server_set_engine_status(world, target, msg)?;
        }
        explosive::dud::RPC_PICKUP if is("DudTimedExplosive") => {
            explosive::dud::rpc_pickup(world, player, target);
        }
        _ => return tools::on_rpc(world, player, target, msg),
    }
    Ok(true)
}

/// Every frame, in the FixedUpdate slot (after the vehicles', before the Update-phase scenario
/// steps and invokes): the bodies' due fixed steps (`ServerProjectile.FixedUpdate`, a Rigidbody's).
pub fn fixed_step(world: &mut World) {
    flight::tick(world);
}

/// Every frame (Inbound): the fuses due, the fireballs' `Think`s, then what lost its parent.
pub fn frame(world: &mut World) {
    explosive::tick(world);
    fireball::tick(world);
    crate::item_physics::pose_sync::pause(world);
    orphans(world);
    let due = [flight::next_due(world), explosive::next_due(world), fireball::next_due(world)]
        .into_iter()
        .flatten()
        .min_by(f32::total_cmp);
    world.insert_resource(NextDue(due));
}

/// When `frame` next has work (sim seconds), as of its last run: a loop deadline
/// (`Sim::next_deadline`), so a fuse, a `Think` or a fixed step runs on its own time rather than
/// the next packet's. Gotcha: vanilla's server frames are far finer than our Network rate, and a
/// fireball's damage ticks otherwise land in the wrong client action of a replay.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct NextDue(pub Option<f32>);

pub fn next_due(world: &World) -> Option<std::time::Duration> {
    let t = world.get_resource::<NextDue>()?.0.filter(|t| t.is_finite())?;
    Some(std::time::Duration::from_secs_f64(f64::from(t.max(0.0)) + 1e-6))
}

/// port: TimedExplosive.OnParentRemoved (`UnStick`) / DroppedItem.OnParentRemoved — unparented
/// where they are; a world item loses its stuck flag and falls (`item_physics`).
#[crate::probe::hit]
fn orphans(world: &mut World) {
    let all: Vec<(Entity, Entity)> =
        crate::entity::net_cached::with_query::<(Entity, &Parented), (), _>(world, |q, world| q.iter(world).map(|(e, p)| (e, p.parent)).collect());
    let lost = all.into_iter().filter(|&(_, p)| world.get_entity(p).is_err());
    for (e, _) in lost.collect::<Vec<_>>() {
        if world.get::<explosive::Explosive>(e).is_some() {
            explosive::stick::unstick(world, e);
            continue;
        }
        world.entity_mut(e).remove::<Parented>();
        crate::children::parenting::clear_saved_parent(world, e);
        world.entity_mut(e).insert(NetworkDirty);
        if crate::base::flags::has(world, e, flags::RESERVED1) {
            crate::item_physics::stick::unstick(world, e);
        } else {
            crate::item_physics::launch(world, e, rsf_physics::Vec3::ZERO);
        }
    }
}

/// The network form of weapon-made entities (`BaseEntity.Save` parent/pose/flags,
/// `DudTimedExplosive.Save`).
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut ProtoEntity) {
    world_object::save(world, e, msg);
    explosive::save(world, e, info, msg);
    flamethrower::save(world, e, msg);
    chainsaw::save(world, e, msg);
}
