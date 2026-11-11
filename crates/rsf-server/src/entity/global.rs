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
