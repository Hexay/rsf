//! One bot's state model, read off what the server sent: own pose, health, inventory and belt,
//! active item, nearby entities (prefab, class chain, position, flags), the open loot panel.

use rsf_net::Vector3;

use super::truth::Truth;
use crate::client::Client;
use crate::inventory::{BELT, MAIN};
use crate::movement::Mover;
use crate::world::{EntityCache, player_flags};

/// How far "nearby" reaches; past this an action needs a walk first.
pub const NEARBY: f32 = 40.0;
/// Parents followed for a child's position (a lock on a shelter's door has two).
const MAX_PARENTS: usize = 4;

#[derive(Debug, Clone)]
pub struct Near {
    pub id: u64,
    pub prefab: u32,
    pub pos: Vector3,
    pub flags: i32,
    pub dist: f32,
    pub parent: u64,
    /// A player entity's userid and flags.
    pub player: Option<(u64, i32)>,
}

#[derive(Debug, Clone, Copy)]
pub struct Held {
    pub uid: u64,
    pub itemid: i32,
    pub amount: i32,
    pub slot: i32,
    pub container: usize,
    /// Its held entity's net id, 0 when it has none.
    pub entity: u64,
}

#[derive(Debug, Clone, Default)]
pub struct View {
    pub own_id: u64,
    pub own_prefab: u32,
    pub pos: Vector3,
    pub health: f32,
    pub dead: bool,
    pub player_flags: i32,
    pub active_item: u64,
    pub items: Vec<Held>,
    pub main_uid: u64,
    pub belt_uid: u64,
    pub near: Vec<Near>,
    /// Global-group managers (clans, relationships): no position, reached from anywhere.
    pub globals: Vec<Near>,
    /// The mountable we sit on, 0 when none.
    pub mounted: u64,
    pub loot_entity: u64,
    /// The open loot session's container uids.
    pub loot_containers: Vec<u64>,
    /// Items in the open loot containers: (uid, container uid).
    pub loot_items: Vec<(u64, u64)>,
}

pub fn dist(a: &Vector3, b: &Vector3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

/// `pos` in the space of `parent` as a world position (its parents' yaw only); as it is without a parent.
pub(super) fn world_pos(cache: &EntityCache, pos: &Vector3, parent: u64) -> Vector3 {
    let up = |id: u64| (id != 0).then(|| cache.get(id)).flatten();
    std::iter::successors(up(parent), |p| up(p.parent)).take(MAX_PARENTS).fold(pos.clone(), |at, p| {
        let (s, k) = p.rot.y.to_radians().sin_cos();
        Vector3 { x: p.pos.x + at.x * k + at.z * s, y: p.pos.y + at.y, z: p.pos.z - at.x * s + at.z * k }
    })
}

/// Where we are in the world; seated, mount-local as the mover has it.
/// Gotcha: standing on a boat, the mover's and the cached position are boat-local.
pub(super) fn own_pos(cache: &EntityCache, m: &Mover, mounted: u64) -> Vector3 {
    match cache.own_player() {
        Some(own) if own.parent != 0 && mounted == 0 => {
            let local = if m.parent == own.parent { &m.pos } else { &own.pos };
            world_pos(cache, local, own.parent)
        }
        _ => m.pos.clone(),
    }
}

impl View {
    pub fn of(c: &Client) -> Self {
        let mut v = Self::default();
        if let Some(own) = c.cache.own_player() {
            v.own_id = own.id;
            v.own_prefab = own.prefab_id;
            if let Some(p) = &own.player {
                v.health = p.health;
                v.player_flags = p.flags;
                v.dead = p.lifestate != 0;
                v.mounted = p.mounted;
            }
        }
        if let Some(m) = &c.mover {
            v.pos = own_pos(&c.cache, m, v.mounted);
            v.active_item = m.active_item;
        }
        let inv = &c.state.inventory;
        for (ty, cont) in inv.containers.iter().enumerate() {
            for i in cont.iter().flat_map(|c| &c.contents) {
                v.items.push(Held {
                    uid: i.uid.0,
                    itemid: i.itemid,
                    amount: i.amount,
                    slot: i.slot,
                    container: ty,
                    entity: i.held_entity.0,
                });
            }
        }
        v.main_uid = inv.container_uid(MAIN).unwrap_or(0);
        v.belt_uid = inv.container_uid(BELT).unwrap_or(0);
        for e in c.cache.iter() {
            // Global-group managers sit at the origin: targets with no approach.
            if e.group == 0 && e.parent == 0 && e.player.is_none() {
                v.globals.push(Near {
                    id: e.id,
                    prefab: e.prefab_id,
                    pos: v.pos.clone(),
                    flags: e.flags,
                    dist: 0.0,
                    parent: 0,
                    player: None,
                });
                continue;
            }
            let parent = (e.parent != 0).then(|| c.cache.get(e.parent)).flatten();
            if parent.is_some_and(|p| p.player.is_some() && p.id != v.own_id) {
                continue;
            }
            let pos = match parent {
                Some(p) if p.id == v.own_id => v.pos.clone(),
                _ => world_pos(&c.cache, &e.pos, e.parent),
            };
            let d = dist(&pos, &v.pos);
            if e.id == v.own_id || (d > NEARBY && e.parent != v.own_id) {
                continue;
            }
            v.near.push(Near {
                id: e.id,
                prefab: e.prefab_id,
                pos,
                flags: e.flags,
                dist: d,
                parent: e.parent,
                player: e.player.as_ref().map(|p| (p.userid, p.flags)),
            });
        }
        v.near.sort_by(|a, b| a.dist.total_cmp(&b.dist).then(a.id.cmp(&b.id)));
        let loot = &c.state.loot;
        if loot.is_open() {
            v.loot_entity = loot.entity;
            for cont in &loot.containers {
                v.loot_containers.push(cont.uid.0);
                v.loot_items
                    .extend(cont.contents.iter().map(|i| (i.uid.0, cont.uid.0)));
            }
        }
        v
    }

    pub fn sleeping(&self) -> bool {
        self.player_flags & player_flags::SLEEPING != 0
    }

    /// `BasePlayer.PlayerFlags.Wounded`.
    pub fn wounded(&self) -> bool {
        self.player_flags & WOUNDED != 0
    }

    pub fn item(&self, itemid: i32) -> Option<Held> {
        self.items.iter().find(|i| i.itemid == itemid).copied()
    }

    pub fn belt_free_slot(&self) -> Option<i8> {
        (0..6).find(|s| !self.items.iter().any(|i| i.container == BELT && i.slot == *s as i32))
    }

    /// Nearby world entities (not parented to a player) whose class chain has `class`.
    pub fn near_of<'a>(&'a self, truth: &'a Truth, class: &'a str) -> impl Iterator<Item = &'a Near> {
        self.near
            .iter()
            .filter(move |n| truth.is(n.prefab, class) && n.parent != self.own_id)
    }

    /// Our own held entities (children of our player) of `class`.
    pub fn held_of<'a>(&'a self, truth: &'a Truth, class: &'a str) -> impl Iterator<Item = &'a Near> {
        self.near
            .iter()
            .filter(move |n| n.parent == self.own_id && truth.is(n.prefab, class))
    }

    /// Our own player as an RPC target.
    pub fn own(&self) -> Near {
        Near {
            id: self.own_id,
            prefab: self.own_prefab,
            pos: self.pos.clone(),
            flags: 0,
            dist: 0.0,
            parent: 0,
            player: None,
        }
    }

    pub fn other_players(&self) -> impl Iterator<Item = &Near> {
        self.near.iter().filter(|n| n.player.is_some())
    }
}

/// `BasePlayer.PlayerFlags.Wounded` (BasePlayer.PlayerFlags, bit 6).
pub const WOUNDED: i32 = 64;
