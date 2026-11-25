//! `GlobalNetworkHandler`: the `net_global` entity in the global group (0). Vanilla spawns it with
//! the server and sends its snapshot to every joining player whose ClientReady asked for global
//! networking (PlayerInit → `StartSendingSnapshot`). M1 has no global entity data to follow it.

use bevy_ecs::prelude::*;

use super::visibility::GLOBAL_GROUP;
use super::{NetIds, NetIndex, Networkable, Transform};
use super::{groups::Groups, save::send_snapshot};

/// `StringPool.Get("assets/bundled/prefabs/system/net_global.prefab")`.
pub const NET_GLOBAL_PREFAB: u32 = 3_337_594_668;

#[derive(Resource, Debug, Clone, Copy)]
pub struct GlobalNetworkHandler(pub Entity);

/// port: ServerMgr.CreateImportantEntity — `net_global` into the global group unless the save
/// restored one. Without a save it is the first networkable of a run. The other important
/// entities (net_env, tree_manager, …) only exist when restored (TODO without a save).
#[crate::probe::hit]
pub fn create_if_missing(world: &mut World) {
    let restored = world
        .query::<(Entity, &Networkable)>()
        .iter(world)
        .find(|(_, n)| n.prefab_id == NET_GLOBAL_PREFAB)
        .map(|(e, _)| e);
    if let Some(e) = restored {
        world.insert_resource(GlobalNetworkHandler(e));
        return;
    }
    let id = world.resource_mut::<NetIds>().take();
    let net = Networkable {
        id,
        prefab_id: NET_GLOBAL_PREFAB,
        group: Some(GLOBAL_GROUP),
        creation_frame: 0,
    };
    let e = world.spawn((net, Transform::default())).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    world.resource_mut::<Groups>().join(GLOBAL_GROUP, id);
    world.insert_resource(GlobalNetworkHandler(e));
}

/// port: GlobalNetworkHandler.StartSendingSnapshot — `Net.limit_global_update_broadcast` is on
/// by default, so only to a connection with `globalNetworking`; `SendSnapshot` has no
/// `serverData` to send.
#[crate::probe::hit]
pub fn start_sending_snapshot(world: &mut World, player: Entity, global_networking: bool) {
    if !global_networking {
        return;
    }
    if let Some(&GlobalNetworkHandler(g)) = world.get_resource::<GlobalNetworkHandler>() {
        send_snapshot(world, player, g);
    }
}

pub const SEND_GLOBAL_NETWORK_UPDATE: &str = "BaseNetworkable.SendGlobalNetworkUpdate";

/// A `Networkable` was added under lockstep: its Spawn's tail is pending ([`spawn_finished`]).
pub(super) fn note_spawning(world: &mut bevy_ecs::world::DeferredWorld, e: Entity) {
    if let Some(mut h) = world.get_resource_mut::<super::invoke_handler::InvokeHandler>() {
        h.spawning.push(e);
    }
}

/// A pending spawn was killed before its tail.
pub(super) fn drop_spawning(world: &mut bevy_ecs::world::DeferredWorld, e: Entity) {
    if let Some(mut h) = world.get_resource_mut::<super::invoke_handler::InvokeHandler>() {
        h.spawning.retain(|&s| s != e);
    }
}

/// At ours' end of Spawn (its `SendNetworkUpdateImmediate`), once per spawn; lockstep's handler only.
pub(super) fn spawn_finished(world: &mut World, e: Entity) {
    let Some(mut h) = world.get_resource_mut::<super::invoke_handler::InvokeHandler>() else { return };
    let Some(i) = h.spawning.iter().position(|&s| s == e) else { return };
    h.spawning.swap_remove(i);
    invoke_send_global_network_update(world, e);
}

/// port: BaseNetworkable.Spawn's `Invoke(SendGlobalNetworkUpdate, 0)`. The action is cadence only
/// (TODO `TrySendNetworkUpdate`'s global entity data). Hit only for a spawn: a plain
/// `SendNetworkUpdateImmediate` would otherwise show a Spawn callee vanilla never makes.
#[crate::probe::hit(vector = skip("lockstep handler state"))]
fn invoke_send_global_network_update(world: &mut World, e: Entity) {
    super::invoke_handler::invoke_randomized(world, e, SEND_GLOBAL_NETWORK_UPDATE, 0.0, -1.0, 0.0);
}
