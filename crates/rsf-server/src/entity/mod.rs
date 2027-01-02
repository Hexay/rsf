//! Networked entities: ids, network groups, the player, snapshots, and the Network-schedule
//! systems. Vanilla splits this across `BaseNetworkable`, `BaseEntity`, `BasePlayer` and
//! Facepunch.Network's `Networkable`/`Visibility`.

pub mod admission;
pub mod antihack;
pub mod antihack_env;
mod antihack_hook;
pub mod accessory;
mod antihack_life;
pub mod antihack_log;
pub mod antihack_speed;
pub mod associated;
pub mod attack;
pub mod body_facing;
pub mod bot_colliders;
pub mod bot_ids;
pub mod bounds;
pub mod ext_port;
pub mod misc_world_port;
pub mod broadcast;
pub mod cast_noclip;
pub mod child_colliders;
pub mod collider_bodies;
pub mod base_misc_port;
pub mod close_connections;
pub mod networkable_groups_port;
pub mod colliders;
pub mod class_saves;
pub mod components_port;
pub mod force_triggers;
pub mod demo_snapshot;
pub mod entity_tree_port;
pub mod entity_updates;
pub mod estimated;
pub mod file_request;
pub mod file_storage;
pub mod flag_colliders;
pub mod global;
pub mod global_handler_port;
pub mod group_order;
pub mod group_pins;
pub mod flags_port;
pub mod groups;
pub mod hierarchy_port;
pub mod guards;
pub mod held;
pub mod held_children;
pub mod held_parent;
pub mod move_guards;
mod move_guards_vector;
pub mod nested_colliders;
pub mod nested_loot;
pub mod nested_move;
pub mod on_broken;
pub mod held_port;
pub mod holster;
pub mod hostility;
pub mod id_pins;
pub mod init_flags;
pub mod inventory;
pub(crate) mod inventory_tick;
mod inventory_cook;
pub mod invoke;
pub mod invoke_actions;
pub mod invoke_fixed;
pub mod invoke_handler;
pub mod invoke_lockstep;
pub mod invoke_sender;
pub mod invoke_tick;
pub mod kill;
pub mod life_story;
pub mod lights;
pub mod loading;
pub mod map_entities;
pub mod map_post;
pub mod map_prefabs;
pub mod map_spawn;
pub mod msg_pool;
pub mod contents_dirty;
pub mod net_cache;
pub mod net_queue;
pub mod net_cached;
pub mod network;
pub mod networkable_port;
pub mod player;
pub mod player_actions;
mod player_reports;
mod player_consts;
pub mod player_belt;
pub mod player_cleanup;
pub mod player_clothing;
pub mod player_eyes;
pub mod player_flags;
pub mod player_move;
pub mod player_net;
pub mod player_shape;
pub mod player_stall;
pub mod player_state;
pub mod player_triggers;
pub mod underground;
pub mod loot_rads;
pub mod player_grid;
pub mod player_held;
pub mod player_inv_events;
pub mod player_inv_find;
pub mod player_life;
pub mod player_lookup;
pub mod player_misc;
pub mod player_missions;
pub mod rust_log;
pub mod player_model;
pub mod player_mount;
pub mod position_net;
pub mod position_tick;
pub(crate) mod position_tick_vector;
pub mod regroup;
pub mod respawn;
pub mod root_pose;
pub mod rpc;
pub mod rpc_inventory;
mod rpc_item_cmd;
pub mod server_fall;
pub mod swap_hotbar;
pub mod rpc_server;
pub mod sash;
pub mod scheduled_death;
pub mod secondary;
pub mod shield;
pub mod sleep_time;
pub mod save;
pub mod save_chain;
pub(crate) mod save_player;
mod save_secrets;
pub mod saved;
pub mod snapshot_spawn;
pub mod spawn;
pub mod standing;
pub mod input_state_port;
pub mod scriptable_port;
pub mod state_port;
pub mod stream;
pub mod sync_vars;
mod teleport;
pub mod tick;
pub mod tick_history;
pub mod tiles;
pub mod transfer_port;
pub mod trigger_base_misc_port;
pub mod trigger_overrides_port;
pub mod trigger_frame;
pub mod trigger_port;
pub mod trigger_subclass_port;
pub mod work_queue_port;
pub mod time_average;
pub mod torch;
pub mod tree_spawn;
pub mod trees;
pub mod valid_bounds;
pub mod visibility;
pub mod warm_cache;
pub mod player_pins;
pub mod world_item;

use bevy_ecs::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::math::Vec3;

/// `NetworkableId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetId(pub u64);

/// `Network.Server.TakeUID`: ids start after 1024 (Facepunch.Network/Network/Server.cs:59, 118-139).
/// A replay also knows ids vanilla gave out later (`reserve`) or earlier (`rebase`): see
/// docs/net/replay/HOW-IT-WORKS.md § How it works (uid sequence).
#[derive(Resource, Debug, Clone)]
pub struct NetIds {
    last: u64,
    /// Registered, reserved, and taken while rebased: `take` skips them. Pruned by `seal`.
    known: FxHashSet<u64>,
    /// `last` before `rebase`.
    outer: Option<u64>,
    /// `raise`'s `last`, and whether the running `rebase` is onto an id up to it.
    mark: u64,
    old: bool,
    /// Ids taken or registered within `ISSUED_SPAN` of `last` (`take_next_as`).
    issued: std::collections::BTreeSet<u64>,
    /// Highest `last` a `rewind` set back from: ids up to it may be given again, as vanilla's would.
    rewound: u64,
}

impl Default for NetIds {
    fn default() -> Self {
        Self { last: 1024, known: FxHashSet::default(), outer: None, mark: 0, old: false, issued: Default::default(), rewound: 0 }
    }
}

const ISSUED_SPAN: u64 = 1 << 16;

impl NetIds {
    /// [`aside`](Self::aside)'s ids start past this.
    pub const ASIDE: u64 = 1 << 40;

    /// [`take_uid`](Self::take_uid), logged with this call's site.
    #[track_caller]
    pub fn take(&mut self) -> NetId {
        // outside #[hit]: its body runs in a closure, where Location::caller() is the closure's own
        let at = std::panic::Location::caller();
        let id = self.take_uid();
        crate::determinism::spawnlog::took(id.0, at);
        id
    }

    /// port: Network.Server.TakeUID
    #[crate::probe::hit]
    fn take_uid(&mut self) -> NetId {
        self.last += 1;
        if self.past_mark() {
            self.last = Self::ASIDE + 1;
        }
        // Rebased below ids already given out (a pin spawned after a later uid): never reissue one.
        while self.known.contains(&self.last) || (self.outer.is_some() && self.issued.contains(&self.last)) {
            self.last += 1;
            if self.past_mark() {
                self.last = Self::ASIDE + 1;
            }
        }
        if self.outer.is_some() {
            self.known.insert(self.last);
        }
        debug_assert!(self.last <= self.rewound || !self.issued.contains(&self.last), "NetIds::take reissued uid {}", self.last);
        self.issue(self.last);
        NetId(self.last)
    }

    fn issue(&mut self, id: u64) {
        self.issued.insert(id);
        if self.issued.len() as u64 > 2 * ISSUED_SPAN {
            self.issued = self.issued.split_off(&self.last.saturating_sub(ISSUED_SPAN));
        }
    }

    /// The next `take` gives `id` (an id the recording gave, `entity::id_pins`), passing over the
    /// ids already issued it would reach again; a no-op while rebased or when it can't tell `id`
    /// is free.
    pub fn take_next_as(&mut self, id: u64) {
        if self.outer.is_some() || id == 0 || self.known.contains(&id) || self.issued.contains(&id) {
            return;
        }
        if id <= self.last {
            if self.issued.first().is_none_or(|&f| f > id) {
                return;
            }
            self.known.extend(self.issued.range(id + 1..=self.last));
        }
        self.last = id - 1;
    }

    /// port: Network.Server.RegisterUID
    #[crate::probe::hit]
    pub fn register(&mut self, id: NetId) {
        self.last = self.last.max(id.0);
        self.known.insert(id.0);
        self.issue(id.0);
    }

    /// Vanilla's counter stood at `last`: takes go on after it. Whose id `last` is stays open, so a `rebase` may give it.
    /// An entity older than that never takes one after it: ours' contents can be more than vanilla's were, and go aside.
    pub fn raise(&mut self, last: u64) {
        self.last = self.last.max(last);
        self.mark = last;
    }

    /// Rebased onto an entity made before the mark, and out of ids from before it.
    fn past_mark(&self) -> bool {
        self.old && self.last > self.mark && self.last < Self::ASIDE
    }

    pub fn registered(&self) -> impl Iterator<Item = u64> {
        self.known.iter().copied()
    }

    /// An id vanilla gave out later in the recording; `take` passes over it.
    pub fn reserve(&mut self, id: NetId) {
        self.known.insert(id.0);
    }

    /// Ends `reserve`: the id is `take`'s again, unless it was given out meanwhile.
    pub fn unreserve(&mut self, id: NetId) {
        if !self.issued.contains(&id.0) {
            self.known.remove(&id.0);
        }
    }

    /// Undoes `register`: nothing holds the id any more, and `take` may reach it.
    pub fn forget(&mut self, id: NetId) {
        self.known.remove(&id.0);
        self.issued.remove(&id.0);
    }

    /// Neither issued, registered nor reserved.
    pub fn free(&self, id: NetId) -> bool {
        !self.known.contains(&id.0) && !self.issued.contains(&id.0)
    }

    /// Takes continue after `base` (an entity vanilla spawned back then) until `restore`, passing
    /// over every known or issued id.
    pub fn rebase(&mut self, base: u64) {
        self.outer.get_or_insert(self.last);
        self.last = base;
        self.old = base <= self.mark;
    }

    /// Ends `rebase`: takes go on after the highest id given out.
    pub fn restore(&mut self) {
        if let Some(outer) = self.outer.take() {
            self.last = if self.old { outer } else { self.last.max(outer) };
        }
        self.old = false;
    }

    pub fn last(&self) -> u64 {
        self.last
    }

    /// Takes continue after `last` again; ids registered past it stay known (taken over).
    pub fn rewind(&mut self, last: u64) {
        self.rewound = self.rewound.max(self.last);
        self.last = self.last.min(last);
    }

    /// Runs `f` with takes far past any id vanilla gives in a window, then resumes where they
    /// were: entities vanilla had made before the window that ours makes at startup.
    /// Gotcha: a save holding such an id restores the counter past `ASIDE`; takes then just go on.
    pub fn aside<R>(world: &mut World, f: impl FnOnce(&mut World) -> R) -> R {
        if world.resource::<NetIds>().last >= Self::ASIDE {
            return f(world);
        }
        let last =std::mem::replace(&mut world.resource_mut::<NetIds>().last, Self::ASIDE);
        let r = f(world);
        let mut ids = world.resource_mut::<NetIds>();
        let taken = ids.last;
        ids.known.extend(Self::ASIDE + 1..=taken);
        ids.last = last;
        r
    }

    /// Fresh takes continue `k` later (`rsf.canary uidbase`).
    pub fn skip(&mut self, k: u64) {
        self.last += k;
    }

    /// Forgets the known ids `take` can no longer reach.
    pub fn seal(&mut self) {
        let last = self.last;
        self.known.retain(|&k| k > last);
    }
}

/// Every spawned networkable by id, the scans kept over them (`net_cached`), and each Gen2 NPC's
/// `NPCNetworking` (`npc::networking`; not a component: its first insert would move the NPC to a
/// new archetype and reorder other queries' output).
#[derive(Resource, Debug, Default)]
pub struct NetIndex(pub FxHashMap<NetId, Entity>, pub net_cached::Caches, pub FxHashMap<NetId, rsf_ai::networking::NpcNetworking>);

/// `BaseNetworkable` + its `Networkable`. Spawning one enters `BaseEntity.saveList` (`persist`).
#[derive(Component, Debug, Clone)]
#[require(networkable_port::NetChildren)]
#[component(
    on_add = networkable_added,
    on_insert = net_cached::inserted,
    on_discard = net_cached::discarded,
    on_remove = networkable_removed
)]
pub struct Networkable {
    pub id: NetId,
    pub prefab_id: u32,
    /// `net.group.ID`; `None` until spawned into a group.
    pub group: Option<u32>,
    /// `creationFrame` (`SimTime::frame` at spawn).
    pub creation_frame: u64,
}

/// port: BaseNetworkableEx.IsValid — alive (not null) with a `net` (killed entities lose it).
#[crate::probe::hit]
pub fn is_valid(world: &World, ent: Option<Entity>) -> bool {
    ent.is_some_and(|e| world.get::<Networkable>(e).is_some())
}

fn networkable_added(mut world: bevy_ecs::world::DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    if let Some(n) = world.get::<Networkable>(ctx.entity) {
        crate::determinism::spawnlog::spawned(ctx.entity, n);
    }
    entity_tree_port::add(&world, ctx.entity);
    crate::plugins::hooks::note_spawned(&mut world, ctx.entity);
    global::note_spawning(&mut world, ctx.entity);
    crate::npc::navbuild::hooks::on_spawn(&mut world, ctx.entity);
    regroup::insert_prefab_global_broadcast(&mut world, ctx.entity);
    crate::base::room_occlusion::on_entity_spawned(&mut world, ctx.entity);
    crate::persist::save_list::on_add(world, ctx);
}

fn networkable_removed(mut world: bevy_ecs::world::DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    if let Some(n) = world.get::<Networkable>(ctx.entity) {
        crate::determinism::spawnlog::killed(n);
        let id = n.id;
        if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
            index.2.remove(&id);
        }
    }
    // despawned without `kill`; a killed one has left already
    entity_tree_port::remove(&world, ctx.entity, false);
    crate::npc::navbuild::hooks::on_kill(&mut world, ctx.entity);
    crate::animal::brain::queue::on_kill(&mut world, ctx.entity);
    global::drop_spawning(&mut world, ctx.entity);
    crate::loot::first_looter::on_removed(&mut world, ctx.entity);
    crate::persist::save_list::on_remove(world, ctx);
}

/// `transform.position` and `GetNetworkRotation().eulerAngles` (degrees).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Transform {
    pub position: Vec3,
    pub rotation: Vec3,
}

/// `SendNetworkUpdate()` was called: it takes its place in each subscriber's queue at the insert
/// (`net_queue::queue_at_call`); the cache and the rest follow at the frame's end.
#[derive(Component, Debug, Default)]
#[component(on_add = net_queue::queue_at_call, on_insert = crate::vehicle::track_sends::on_dirty)]
pub struct NetworkDirty;

/// `transform.hasChanged`: broadcast the position on the next Network run.
#[derive(Component, Debug, Default)]
pub struct PositionDirty;
