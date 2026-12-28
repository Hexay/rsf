//! `BasePlayer.RequestParachuteDeploy`: the worn parachute opens under a falling player, who gets on it.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::{Vec3, v3};

use super::mount::vehicle_attempt_mount;
use crate::combat::{health_port, max_health::max_health};
use crate::entity::bounds::{self, StoredRotation};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player_flags::is_mounted;
use crate::entity::player_inv_events::on_clothing_changed;
use crate::entity::rpc_server::RpcError;
use crate::entity::{Networkable, NetworkDirty, body_facing, hierarchy_port, kill, spawn};
use crate::item::Item;
use crate::item::container::BACKPACK_SLOT;
use crate::item::moves::WEAR;
use crate::physics::game_overloads_port::check_sphere_realm;
use crate::physics::game_port::{TriggerInteraction, trace_realm};
use crate::truth::{ItemDefinitions, Prefabs};

const GROUND: i32 = 1_218_674_945;
const CANOPY: i32 = 1_218_543_873;

/// port: BasePlayer.RequestParachuteDeploy(RPCMessage)
#[crate::probe::hit]
pub fn request_parachute_deploy(world: &mut World, player: Entity, _: &mut NetReader) -> Result<(), RpcError> {
    if is_mounted(world, player) || !check_parachute_clearance(world, player) {
        return Ok(());
    }
    let Some((worn, prefab)) = worn_parachute(world, player) else { return Ok(()) };
    let (at, facing) = (bounds::world_frame(world, player).0, StoredRotation::new(body_facing::rotation(world, player)));
    let scale = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(chute) = spawn::create_prefab_with(world, None, prefab, at.into(), facing.euler, scale, facing) else { return Ok(()) };
    hierarchy_port::on_skin_changed(world, chute, 0, worn.skin);
    spawn::finish_entity(world, chute);
    let health = max_health(world, chute) * condition_normalized(&worn);
    health_port::set_health_and_send(world, chute, health);
    vehicle_attempt_mount(world, player, chute)?;
    if !is_mounted(world, player) {
        kill::kill(world, chute);
        return Ok(());
    }
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        inv.containers.0[WEAR].remove(worn.uid);
        inv.containers.0[WEAR].dirty = true;
    }
    on_clothing_changed(world, player);
    world.entity_mut(player).insert(NetworkDirty);
    Ok(())
}

/// port: BasePlayer.CheckParachuteClearance — TODO(exact): the player's own water triggers.
#[crate::probe::hit]
pub fn check_parachute_clearance(world: &mut World, player: Entity) -> bool {
    let at = bounds::world_frame(world, player).0;
    let own = world.get::<Networkable>(player).map(|n| n.id.0);
    let below = v3(at.x, at.y - 5.0, at.z);
    !crate::item_physics::live_water::water_info(world, below, false, true).is_valid
        && trace_realm(world, at, v3(0.0, -1.0, 0.0), 1.0, 6.0, GROUND, own).is_none()
        && !check_sphere_realm(world, Vec3 { y: at.y + 3.5, ..at }, 2.0, CANOPY, TriggerInteraction::UseGlobal)
}

/// The unbroken parachute in the backpack slot, and its vehicle's prefab.
fn worn_parachute(world: &World, player: Entity) -> Option<(Item, u32)> {
    let wear = &world.get::<PlayerInventory>(player)?.containers.0[WEAR];
    let item = wear.items.iter().find(|i| i.position == BACKPACK_SLOT)?;
    if condition_normalized(item) <= 0.0 || item.is_broken() {
        return None;
    }
    let path = world.resource::<ItemDefinitions>().get(item.itemid)?.parachute.as_deref()?;
    Some((item.clone(), world.resource::<Prefabs>().id_of(path)?))
}

/// `Item.conditionNormalized`: 1 without a condition.
fn condition_normalized(item: &Item) -> f32 {
    item.condition.filter(|&(_, max)| max > 0.0).map_or(1.0, |(c, max)| c / max)
}
