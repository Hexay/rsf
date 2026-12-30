//! What plugins send to clients: packets the stand-in's `Network.Net.sv` built with vanilla's own
//! writers (`ClientRPC`, CUI), entity snapshots (`BasePlayer.SendEntitySnapshot`), and the
//! `CommunityEntity` CUI goes through.

use bevy_ecs::prelude::*;
use bytes::Bytes;
use rsf_plugins::Packet;

use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;
use crate::net::{Outbox, Priority, SendInfo, SendMethod};

/// `StringPool.Get("assets/bundled/prefabs/system/server/community.prefab")`.
pub const COMMUNITY_PREFAB: u32 = 2_528_878_115;

/// The CommunityEntity's id for a host started before `CreateImportantEntities` gives it one: no entity ever has it, and
/// what the host sends under it goes out under the real one ([`real`]).
const COMMUNITY_ALIAS: u64 = 1 << 62;

/// What the host is told at its start: the restored entity's net id, else [`COMMUNITY_ALIAS`].
pub(super) fn community_for_host(world: &mut World) -> u64 {
    find_community(world).map_or(COMMUNITY_ALIAS, |id| id.0)
}

/// The entity for a world that ran no `CreateImportantEntities` (replays, bare harnesses).
pub(super) fn ensure_community(world: &mut World) {
    if find_community(world).is_none() {
        // Aside: turning plugins on must not shift the ids the world's entities get.
        crate::entity::NetIds::aside(world, spawn);
    }
}

fn real(world: &mut World, id: u64) -> u64 {
    if id == COMMUNITY_ALIAS { find_community(world).map_or(id, |c| c.0) } else { id }
}

/// An RPC on [`COMMUNITY_ALIAS`] readdressed; its entity id follows the packet's type byte.
fn readdress(world: &mut World, data: &mut [u8]) {
    if data.first() != Some(&rsf_net::MessageType::RPCMessage.wire()) {
        return;
    }
    if let Some(id) = data.get_mut(1..9).and_then(|b| <&mut [u8; 8]>::try_from(b).ok()) {
        *id = real(world, u64::from_le_bytes(*id)).to_le_bytes();
    }
}

/// `CommunityEntity.ServerInstance`'s net id, when it exists.
pub fn find_community(world: &mut World) -> Option<NetId> {
    world.query::<&Networkable>().iter(world).find(|n| n.prefab_id == COMMUNITY_PREFAB).map(|n| n.id)
}

fn spawn(world: &mut World) -> Option<u64> {
    let one = Vec3::new(1.0, 1.0, 1.0);
    if let Some(e) = crate::entity::spawn::spawn_prefab(world, COMMUNITY_PREFAB, Vec3::ZERO, Vec3::ZERO, one) {
        return world.get::<Networkable>(e).map(|n| n.id.0);
    }
    // Truth without the prefab (test content): a bare networkable, as net_global's.
    let id = world.resource_mut::<crate::entity::NetIds>().take();
    let net = Networkable { id, prefab_id: COMMUNITY_PREFAB, group: None, creation_frame: 0 };
    let e = world.spawn((net, crate::entity::Transform::default())).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    Some(id.0)
}

/// `NetWrite.Send` to each recipient that is connected.
pub(super) fn send(world: &mut World, p: Packet) {
    let info = SendInfo {
        method: match p.method {
            1 => SendMethod::ReliableUnordered,
            2 => SendMethod::Unreliable,
            _ => SendMethod::Reliable,
        },
        priority: if p.priority == 0 { Priority::Immediate } else { Priority::Normal },
        channel: p.channel,
    };
    let mut data = p.data;
    readdress(world, &mut data);
    let data = Bytes::from(data);
    for user in p.users {
        let conn = crate::admin::find_by_id(world, user).and_then(|e| world.get::<Player>(e)).and_then(|pl| pl.owner);
        if let Some(conn) = conn {
            world.resource_mut::<Outbox>().send(conn, data.clone(), info);
        }
    }
}

/// port: BasePlayer.SendEntitySnapshot — `net_id`'s snapshot to `user`.
#[crate::probe::hit]
pub(super) fn snapshot(world: &mut World, user: u64, net_id: u64) {
    let net_id = real(world, net_id);
    let target = world.resource::<NetIndex>().0.get(&NetId(net_id)).copied();
    if let (Some(player), Some(target)) = (crate::admin::find_by_id(world, user), target) {
        crate::entity::save::send_snapshot(world, player, target);
    }
}
