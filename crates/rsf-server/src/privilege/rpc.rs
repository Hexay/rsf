//! The tool cupboard's `[RPC_Server]` handlers, all `IsVisible(3)`: `AddAuthorize`,
//! `RemoveSelfAuthorize`, `ClearList`, `RPC_Rotate`.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader, RpcMessage};
use rsf_plugins::Hook;

use crate::plugins::team_hooks as hooks;

use super::cupboard::{self, Privilege};
use crate::entity::player::Player;
use crate::entity::{NetworkDirty, Transform};

pub const ADD_AUTHORIZE: u32 = 82_205_621;
pub const CLEAR_LIST: u32 = 253_307_592;
pub const REMOVE_SELF_AUTHORIZE: u32 = 3_617_985_969;
pub const RPC_ROTATE: u32 = 2_051_750_736;

/// Routes a cupboard RPC; `Ok(false)` when `target` is not a cupboard or the RPC is not one of
/// its own. A short `AddAuthorize` read is the caller's "RPC Error in AddAuthorize" kick.
pub fn on_rpc(
    world: &mut World,
    player: Entity,
    target: Entity,
    msg: &RpcMessage,
) -> Result<bool, &'static str> {
    if world.get::<Privilege>(target).is_none() {
        return Ok(false);
    }
    let name = match msg.name_id {
        ADD_AUTHORIZE => "AddAuthorize",
        CLEAR_LIST => "ClearList",
        REMOVE_SELF_AUTHORIZE => "RemoveSelfAuthorize",
        RPC_ROTATE => "RPC_Rotate",
        _ => return Ok(false),
    };
    if !crate::rpc_surface::guards::test(world, player, target, msg.name_id, crate::rpc_surface::Guard::IsVisible(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "{name} rejected: IsVisible(3)");
        return Ok(true);
    }
    match msg.name_id {
        ADD_AUTHORIZE => add_authorize(world, player, target, &msg.args).map_err(|_| name)?,
        CLEAR_LIST => administrate(world, player, target, name, |w, e| {
            if !hooks::cupboard(w, Hook::OnCupboardClearList, e, player) {
                cupboard::clear_auth_list(w, e);
            }
        }),
        REMOVE_SELF_AUTHORIZE => {
            let id = userid(world, player);
            administrate(world, player, target, name, |w, e| {
                if !hooks::cupboard(w, Hook::OnCupboardDeauthorize, e, player) {
                    cupboard::remove_player(w, e, id);
                }
            });
        }
        _ => rotate(world, player, target),
    }
    Ok(true)
}

fn userid(world: &World, player: Entity) -> u64 {
    world.get::<Player>(player).map_or(0, |p| p.userid)
}

/// `CanInteract` and `CanAdministrate` (no lock, or its `OnTryToOpen`), then `f` and
/// `SendNetworkUpdate`.
fn administrate(
    world: &mut World,
    player: Entity,
    target: Entity,
    name: &str,
    f: impl FnOnce(&mut World, Entity),
) {
    if !crate::loot::pickup::can_interact(world, player)
        || !crate::base::lock::entity_can_open(world, target, player)
    {
        tracing::debug!(target: "rsf_server::validate", "{name} rejected: CanInteract");
        return;
    }
    f(world, target);
    world.entity_mut(target).insert(NetworkDirty);
}

/// port: BuildingPrivlidge.AddAuthorize — `UInt64 targetPlayerId` (read after the gates).
#[crate::probe::hit]
fn add_authorize(
    world: &mut World,
    player: Entity,
    target: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    if !crate::loot::pickup::can_interact(world, player)
        || !crate::base::lock::entity_can_open(world, target, player)
    {
        tracing::debug!(target: "rsf_server::validate", "AddAuthorize rejected: CanInteract/CanAdministrate");
        return Ok(());
    }
    let id = NetReader::new(args).u64()?;
    if hooks::cupboard_authorize(world, target, player, id) {
        return Ok(());
    }
    cupboard::add_player(world, target, id);
    world.entity_mut(target).insert(NetworkDirty);
    Ok(())
}

/// The active item's held entity is a `Hammer`.
fn holds_hammer(world: &World, player: Entity) -> bool {
    let Some(item) = world
        .get::<crate::entity::inventory::PlayerInventory>(player)
        .and_then(|i| i.active())
    else {
        return false;
    };
    let held = world
        .resource::<crate::entity::NetIndex>()
        .0
        .get(&crate::entity::NetId(item.held_entity))
        .copied();
    held.and_then(|h| world.get::<crate::entity::Networkable>(h))
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("Hammer"))
}

/// port: BuildingPrivlidge.RPC_Rotate — `CanBuild` while holding a hammer (no lock, storage
/// adaptor or monitor exists here): turned to face back (`LookRotation(-forward, up)`),
/// `SendNetworkUpdate`, the deployable's place effect.
#[crate::probe::hit]
fn rotate(world: &mut World, player: Entity, target: Entity) {
    let locked = crate::base::slots::get_lock(world, target)
        .is_some_and(|l| crate::base::flags::has(world, l, crate::base::flags::LOCKED));
    if !super::lookup::can_build(world, player) || !holds_hammer(world, player) || locked {
        tracing::debug!(target: "rsf_server::validate", "RPC_Rotate rejected: CanBuild/hammer");
        return;
    }
    if let Some(mut tf) = world.get_mut::<Transform>(target) {
        // LookRotation(-forward, up) of an upright entity is a half turn about up.
        tf.rotation.y = (tf.rotation.y + 180.0).rem_euclid(360.0);
    }
    crate::entity::colliders::remove_colliders(world, target);
    crate::entity::colliders::add_colliders(world, target);
    world.entity_mut(target).insert(NetworkDirty);
    let fx = world
        .get::<crate::building::Placed>(target)
        .and_then(|p| p.construction.deployable.as_ref())
        .and_then(|d| d.place_effect.clone());
    if let (Some(fx), Some(pos)) = (fx, crate::entity::bounds::position(world, target)) {
        crate::combat::effects::run_at(world, &fx, pos, rsf_physics::v3(0.0, 1.0, 0.0), 0);
    }
}
