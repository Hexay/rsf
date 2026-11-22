//! `GlobalNetworkHandler`'s `serverData` (global building blocks, GlobalNetworkHandler.cs:24-218)
//! and its sends. Breadth pass: unwired — `entity::global` is the live handler (cadence only).
//! Sends are returned as `GlobalSend`s for the caller's `ClientRPC`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{GlobalEntityCollection, GlobalEntityData};
use rsf_proto::generated::unityengine::Vector3;

use crate::net::ConnId;

/// `Net.globalNetworkedBases`.
pub const GLOBAL_NETWORKED_BASES: bool = true;
/// `Net.limit_global_update_broadcast`.
pub const LIMIT_GLOBAL_UPDATE_BROADCAST: bool = true;
/// `server.maxpacketsize_globalentities`.
pub const MAX_PACKET_SIZE_GLOBAL_ENTITIES: usize = 1000;

/// `serverData` in .NET `Dictionary` enumeration order (a removed slot is reused first), and
/// `globalConnections`.
#[derive(Resource, Debug, Clone, Default)]
pub struct GlobalServerData {
    slots: Vec<Option<GlobalEntityData>>,
    free: Vec<usize>,
    pub connections: Vec<ConnId>,
}

impl GlobalServerData {
    pub fn values(&self) -> impl Iterator<Item = &GlobalEntityData> {
        self.slots.iter().flatten()
    }

    fn find(&self, id: NetworkableId) -> Option<usize> {
        self.slots.iter().position(|s| s.as_ref().is_some_and(|d| d.uid == id))
    }

    fn set(&mut self, d: GlobalEntityData) {
        let i = self.find(d.uid).unwrap_or_else(|| match self.free.pop() {
            Some(i) => i,
            None => {
                self.slots.push(None);
                self.slots.len() - 1
            }
        });
        self.slots[i] = Some(d);
    }

    fn remove(&mut self, id: NetworkableId) -> bool {
        let Some(i) = self.find(id) else { return false };
        self.slots[i] = None;
        self.free.push(i);
        true
    }
}

/// Who a send goes to: `globalConnections` (limited broadcast) or every connection.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Global(Vec<ConnId>),
    All,
    One(ConnId),
}

#[derive(Debug, Clone, PartialEq)]
pub enum GlobalSend {
    /// `CLIENT_EntityUpdates`.
    Updates(Target, GlobalEntityCollection),
    /// `CLIENT_EntityDeletes`: u16 count, then each id.
    Deletes(Target, Vec<NetworkableId>),
}

/// What `ShouldSendEntity` and `OnEntityUpdate` read of an entity.
#[derive(Debug, Clone, Copy, Default)]
pub struct GlobalView {
    pub destroyed: bool,
    pub has_parent: bool,
    pub group_restricted: bool,
    /// `BaseNetworkable.globalBuildingBlock` (prefab field: `PrefabInfo::global_building_block`).
    pub global_building_block: bool,
    pub prefab_id: u32,
    pub net_id: Option<u64>,
    pub pos: crate::math::Vec3,
    /// `transform.rotation.eulerAngles`. TODO(exact): ours' stored euler vs a quaternion round trip.
    pub rot: crate::math::Vec3,
    /// BuildingBlock: grade, modelState, skinID, customColour.
    pub block: Option<(i32, u64, u64, i32)>,
    /// Door: `flags & Open`.
    pub door_flags: Option<i32>,
}

fn broadcast(d: &GlobalServerData) -> Target {
    if LIMIT_GLOBAL_UPDATE_BROADCAST { Target::Global(d.connections.clone()) } else { Target::All }
}

fn v(p: crate::math::Vec3) -> Vector3 {
    Vector3 { x: p.x, y: p.y, z: p.z }
}

/// port: GlobalNetworkHandler.ShouldSendEntity — a live, unparented, unrestricted global
/// building block.
#[crate::probe::hit]
pub fn should_send_entity(e: &GlobalView) -> bool {
    !e.destroyed && !e.has_parent && !e.group_restricted && e.global_building_block
}

/// port: GlobalNetworkHandler.OnClientConnected
#[crate::probe::hit]
pub fn on_client_connected(d: &mut GlobalServerData, conn: ConnId, global_networking: bool) {
    if global_networking {
        d.connections.push(conn);
    }
}

/// port: GlobalNetworkHandler.OnClientDisconnected
#[crate::probe::hit]
pub fn on_client_disconnected(d: &mut GlobalServerData, conn: ConnId) {
    if let Some(i) = d.connections.iter().position(|&c| c == conn) {
        d.connections.remove(i);
    }
}

/// port: GlobalNetworkHandler.OnEntityUpdate — the entity's data replaces its entry; sent on
/// `send_network_update`.
#[crate::probe::hit]
pub fn on_entity_update(d: &mut GlobalServerData, e: &GlobalView, send_network_update: bool, out: &mut Vec<GlobalSend>) {
    let Some(id) = e.net_id else { return };
    let mut g = GlobalEntityData { prefab_id: e.prefab_id, uid: NetworkableId(id), pos: v(e.pos), rot: v(e.rot), ..Default::default() };
    if let Some((grade, model_state, skin, color)) = e.block {
        (g.grade, g.model_state, g.skin, g.custom_color) = (grade, model_state, skin, color);
    }
    if let Some(f) = e.door_flags {
        g.flags = f & crate::base::flags::OPEN;
    }
    d.set(g.clone());
    if send_network_update {
        send_global_entity(g, broadcast(d), out);
    }
}

/// port: GlobalNetworkHandler.TrySendNetworkUpdate
#[crate::probe::hit]
pub fn try_send_network_update(d: &mut GlobalServerData, e: &GlobalView, out: &mut Vec<GlobalSend>) {
    if should_send_entity(e) {
        on_entity_update(d, e, true, out);
    }
}

/// port: GlobalNetworkHandler.LoadEntitiesOnStartup — every server entity, in `serverEntities`
/// order, without sends.
#[crate::probe::hit]
pub fn load_entities_on_startup(d: &mut GlobalServerData, entities: &[GlobalView]) {
    let mut sink = Vec::new();
    for e in entities.iter().filter(|e| should_send_entity(e)) {
        on_entity_update(d, e, false, &mut sink);
    }
}

/// port: GlobalNetworkHandler.ServerInit — not loading a save: load now (after base).
#[crate::probe::hit]
pub fn server_init(d: &mut GlobalServerData, loading_save: bool, entities: &[GlobalView]) {
    if !loading_save {
        load_entities_on_startup(d, entities);
    }
}

/// port: GlobalNetworkHandler.PostServerLoad
#[crate::probe::hit]
pub fn post_server_load(d: &mut GlobalServerData, entities: &[GlobalView]) {
    load_entities_on_startup(d, entities);
}

/// port: GlobalNetworkHandler.OnEntityKilled
#[crate::probe::hit]
pub fn on_entity_killed(d: &mut GlobalServerData, id: NetworkableId, out: &mut Vec<GlobalSend>) {
    if d.remove(id) {
        send_entity_delete(id, broadcast(d), out);
    }
}

/// port: GlobalNetworkHandler.SendEntityDelete — `min(maxpacketsize_globalentities, 1)` copies.
#[crate::probe::hit]
pub fn send_entity_delete(id: NetworkableId, to: Target, out: &mut Vec<GlobalSend>) {
    if GLOBAL_NETWORKED_BASES {
        out.push(GlobalSend::Deletes(to, vec![id; MAX_PACKET_SIZE_GLOBAL_ENTITIES.min(1)]));
    }
}

/// port: GlobalNetworkHandler.SendGlobalEntities
#[crate::probe::hit]
pub fn send_global_entities(c: GlobalEntityCollection, to: Target, out: &mut Vec<GlobalSend>) {
    if GLOBAL_NETWORKED_BASES {
        out.push(GlobalSend::Updates(to, c));
    }
}

/// port: GlobalNetworkHandler.SendGlobalEntity — a one-entity collection.
#[crate::probe::hit]
pub fn send_global_entity(g: GlobalEntityData, to: Target, out: &mut Vec<GlobalSend>) {
    if GLOBAL_NETWORKED_BASES {
        send_global_entities(GlobalEntityCollection { entities: vec![g] }, to, out);
    }
}

/// port: GlobalNetworkHandler.SendSnapshot — `serverData` in chunks of `maxpacketsize_globalentities`.
#[crate::probe::hit]
pub fn send_snapshot(d: &GlobalServerData, conn: ConnId, out: &mut Vec<GlobalSend>) {
    if !GLOBAL_NETWORKED_BASES {
        return;
    }
    let all: Vec<GlobalEntityData> = d.values().cloned().collect();
    for chunk in all.chunks(MAX_PACKET_SIZE_GLOBAL_ENTITIES) {
        send_global_entities(GlobalEntityCollection { entities: chunk.to_vec() }, Target::One(conn), out);
    }
}
