//! The hammer's demolish on a `DecayEntity`: `DoDemolish` inside the demolish window,
//! `DoImmediateDemolish` for admins; both `Kill(DestroyMode.Gib)` (stability re-checks its
//! neighbours through `Links`' removal hook).

use bevy_ecs::prelude::*;

use super::block::{Block, Decay, Placed, flags};

pub const DO_DEMOLISH: u32 = 2_858_062_413;
pub const DO_IMMEDIATE_DEMOLISH: u32 = 216_608_990;

/// port: DecayEntity.CanDemolish — `IsDemolishSupported` (every `BuildingBlock`, else
/// `canBeDemolished`), `IsDemolishable` (`server.pve` or `Reserved2`), `HasDemolishPrivilege`.
#[crate::probe::port(this = e, player = player)]
fn can_demolish(world: &World, player: Entity, e: Entity) -> bool {
    let Some(p) = world.get::<Placed>(e) else {
        return false;
    };
    if is_boat_block(world, e) {
        return has_boat_demolish_privilege(world, player, e, p.owner);
    }
    let supported = world.get::<Block>(e).is_some() || p.construction.can_be_demolished;
    let pve = world.resource::<crate::config::ServerConfig>().decay.pve;
    supported && (pve || p.flags & flags::DEMOLISH != 0) && has_demolish_privilege(world, player, e)
}

/// port: DecayEntity.HasDemolishPrivilege — `IsBuildingAuthed` at the entity: an authorising
/// cupboard is required.
#[crate::probe::port(this = e, player = player)]
fn has_demolish_privilege(world: &World, player: Entity, e: Entity) -> bool {
    crate::privilege::lookup::entity_obb(world, e)
        .is_some_and(|o| crate::privilege::lookup::is_building_authed_at(world, player, &o))
}

/// A `BoatBuildingBlock`: its `IsDemolishable` is always true (`AlwaysDemolishable`).
fn is_boat_block(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::prefab(world, e).is_some_and(|p| p.fields.base.boat_block.is_some())
}

/// port: BoatBuildingBlock.HasDemolishPrivilege — not on a finished boat; the block's owner, else whom the station's
/// steering wheel lists.
#[crate::probe::hit]
fn has_boat_demolish_privilege(world: &World, player: Entity, e: Entity, owner: u64) -> bool {
    let on_boat = crate::entity::networkable_port::get_parent_entity(world, e).is_some_and(|p| crate::deployable::ctx::is(world, p, "PlayerBoat"));
    if on_boat {
        return false;
    }
    use crate::deployable::boat_station_wheel::{can_player_demolish, get_for_player};
    world.get::<crate::entity::player::Player>(player).is_some_and(|p| p.userid == owner)
        || get_for_player(world, player).is_some_and(|s| can_player_demolish(world, s, player))
}

/// port: DecayEntity.OnRpcMessage — both RPCs' `[RPC_Server.MaxDistance(3)]` gates the handler.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, e: Entity, rpc: u32) {
    if !crate::rpc_surface::guards::test(world, player, e, rpc, crate::rpc_surface::Guard::distance(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "RPC {rpc} rejected: MaxDistance(3)");
        return;
    }
    match rpc {
        DO_DEMOLISH => do_demolish(world, player, e),
        DO_IMMEDIATE_DEMOLISH => do_immediate_demolish(world, player, e),
        _ => {}
    }
}

fn can_interact(world: &World, player: Entity, rpc: &str) -> bool {
    let ok = crate::loot::pickup::can_interact(world, player);
    if !ok {
        tracing::debug!(target: "rsf_server::validate", "{rpc} rejected: CanInteract");
    }
    ok
}

/// port: DecayEntity.DoDemolish
#[crate::probe::port(this = e)]
fn do_demolish(world: &mut World, player: Entity, e: Entity) {
    if !can_interact(world, player, "DoDemolish") {
        return;
    }
    if !can_demolish(world, player, e) {
        tracing::debug!(target: "rsf_server::validate", "DoDemolish rejected: CanDemolish");
        return;
    }
    if crate::plugins::world_hooks::structure_demolish(world, e, player, false) {
        return;
    }
    crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
}

/// port: DecayEntity.DoImmediateDemolish — admins only, no window.
#[crate::probe::port(this = e)]
fn do_immediate_demolish(world: &mut World, player: Entity, e: Entity) {
    if !can_interact(world, player, "DoImmediateDemolish") {
        return;
    }
    if !crate::entity::player_flags::is_admin(world, player) {
        tracing::debug!(target: "rsf_server::validate", "DoImmediateDemolish rejected: not admin");
        return;
    }
    if crate::plugins::world_hooks::structure_demolish(world, e, player, true) {
        return;
    }
    crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
}

/// Whether `e` takes the `DecayEntity` RPCs: by its class, as decay entities restored or spawned
/// outside building lack the `Decay` component.
pub fn is_decay_entity(world: &World, e: Entity) -> bool {
    world.get::<Decay>(e).is_some()
        || world
            .get::<crate::entity::Networkable>(e)
            .zip(world.get_resource::<crate::truth::Prefabs>())
            .and_then(|(n, p)| p.get(n.prefab_id))
            .is_some_and(|p| p.is("DecayEntity"))
}
