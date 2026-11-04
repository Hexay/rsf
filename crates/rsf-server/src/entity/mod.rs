//! Networked entities: ids, network groups, the player, snapshots, and the Network-schedule
//! systems. Vanilla splits this across `BaseNetworkable`, `BaseEntity`, `BasePlayer` and
//! Facepunch.Network's `Networkable`/`Visibility`.

pub mod admission;
pub mod antihack;
pub mod antihack_env;
mod antihack_life;
pub mod associated;
pub mod attack;
pub mod bounds;
pub mod cast_noclip;
pub mod colliders;
pub mod entity_updates;
pub mod estimated;
pub mod file_request;
pub mod global;
pub mod groups;
pub mod guards;
pub mod held;
pub mod held_parent;
pub mod holster;
pub mod inventory;
mod inventory_cook;
pub mod invoke;
pub mod kill;
pub mod life_story;
pub mod loading;
pub mod net_cache;
pub mod net_cached;
pub mod network;
pub mod player;
pub mod regroup;
pub mod respawn;
pub mod rpc;
pub mod rpc_inventory;
mod rpc_item_cmd;
pub mod swap_hotbar;
pub mod rpc_server;
pub mod sash;
pub mod save;
pub mod saved;
pub mod spawn;
pub mod tick;
pub mod tick_history;
pub mod tiles;
pub mod time_average;
pub mod torch;
pub mod trees;
pub mod visibility;
pub mod world_item;

use bevy_ecs::prelude::*;
use rustc_hash::FxHashMap;

use crate::math::Vec3;

/// `NetworkableId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetId(pub u64);

/// `Network.Server.TakeUID`: ids start after 1024 (Facepunch.Network/Network/Server.cs:59, 118-139).
#[derive(Resource, Debug)]
pub struct NetIds {
    last: u64,
}

impl Default for NetIds {
    fn default() -> Self {
        Self { last: 1024 }
    }
}

impl NetIds {
    /// port: Network.Server.TakeUID
    pub fn take(&mut self) -> NetId {
        self.last += 1;
        NetId(self.last)
    }

    /// port: Network.Server.RegisterUID
    pub fn register(&mut self, id: NetId) {
        self.last = self.last.max(id.0);
    }
}

/// Every spawned networkable by id, and the scans kept over them (`net_cached`).
#[derive(Resource, Debug, Default)]
pub struct NetIndex(pub FxHashMap<NetId, Entity>, pub net_cached::Caches);

/// `BaseNetworkable` + its `Networkable`. Spawning one enters `BaseEntity.saveList` (`persist`).
#[derive(Component, Debug, Clone)]
#[component(
    on_add = crate::persist::save_list::on_add,
    on_insert = net_cached::bump_generation,
    on_discard = net_cached::bump_generation,
    on_remove = crate::persist::save_list::on_remove
)]
pub struct Networkable {
    pub id: NetId,
    pub prefab_id: u32,
    /// `net.group.ID`; `None` until spawned into a group.
    pub group: Option<u32>,
    /// `creationFrame` (`SimTime::frame` at spawn).
    pub creation_frame: u64,
}

/// `transform.position` and `GetNetworkRotation().eulerAngles` (degrees).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Vec3,
}

/// `SendNetworkUpdate()` was called: queued for each subscriber's next update at the frame's end
/// (`admission`).
#[derive(Component, Debug, Default)]
pub struct NetworkDirty;

/// `transform.hasChanged`: broadcast the position on the next Network run.
#[derive(Component, Debug, Default)]
pub struct PositionDirty;
