//! One side's knowledge of the world as its server packets reveal it: entities (prefab,
//! position), the own player, its containers and items. Remapping resolves ids against two.

use std::collections::HashMap;

use capdiff::names::Names;
use rsf_net::Packet;
use rsf_proto::generated::protobuf::{Entity, ItemContainer, PlayerUpdateLoot, UpdateItemContainer};
use rsf_proto::{Limits, Message};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ent {
    pub prefab: u32,
    pub pos: [f32; 3],
    pub parent: u64,
    /// A dropped item's (itemid, amount); itemid 0 for other entities.
    pub item: (i32, i32),
    /// A corpse's or dropped container's dead player (`corpse_owner`).
    pub owner: u64,
}

/// `lootableCorpse.playerID` (player corpses, backpacks); 0 for other entities. Bots die on the
/// same spot again and again: position alone pairs one player's corpse with another's.
pub fn corpse_owner(e: &Entity) -> u64 {
    e.lootable_corpse.as_ref().map_or(0, |l| l.player_id)
}

/// `ItemRole::container` of the open loot panel's first container (the k-th is `LOOT + k`).
pub const LOOT: usize = 3;

/// An item by role: (`PlayerInventory.Type` or `LOOT + k`, slot, itemid), its held entity and its contents' container uid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemRole {
    pub container: usize,
    pub slot: i32,
    pub itemid: i32,
    pub held: u64,
    pub contents: u64,
}

#[derive(Debug, Default)]
pub struct View {
    pub userid: u64,
    pub own: Option<u64>,
    pub ents: HashMap<u64, Ent>,
    pub containers: [u64; 3],
    pub items: HashMap<u64, ItemRole>,
    /// The open loot panel's container uids (the last `UpdateLoot`), in order.
    pub loot: Vec<u64>,
    /// Every player seen, userid → net id (other replayed players map by userid).
    pub players: HashMap<u64, u64>,
    /// `entity.spawn` replies (`spawned <name>[<id>] at …`) in order: (name, id).
    pub spawned: Vec<(String, u64)>,
}

/// `spawned <name>[<id>] at (x, y, z)` → (name, id).
pub fn spawn_reply(s: &str) -> Option<(String, u64)> {
    let rest = s.strip_prefix("spawned ")?;
    let (name, rest) = rest.split_once('[')?;
    let (id, _) = rest.split_once(']')?;
    Some((name.to_owned(), id.parse().ok()?))
}

impl View {
    pub fn new(userid: u64) -> Self {
        Self {
            userid,
            ..Self::default()
        }
    }

    pub fn feed(&mut self, p: &Packet, names: &Names) {
        match p {
            Packet::Entities(e) => self.entity(&e.entity),
            Packet::EntityPosition(e) => {
                if let Some(ent) = self.ents.get_mut(&e.id) {
                    ent.pos = [e.position.x, e.position.y, e.position.z];
                }
            }
            Packet::EntityDestroy(d) => {
                self.ents.remove(&d.id);
            }
            Packet::ConsoleMessage(m) => self.spawned.extend(spawn_reply(&m.0)),
            Packet::ConsoleCommandS2C(c) => self.spawned.extend(spawn_reply(&c.0)),
            Packet::RpcMessage(r)
                if Some(r.entity) == self.own && names.get(r.name_id) == "updateditemcontainer" =>
            {
                if let Ok(u) = UpdateItemContainer::decode(&r.args, Limits::NONE)
                    && let (Ok(ty), Some(c)) = (usize::try_from(u.r#type), u.container.first())
                    && ty < 3
                {
                    self.container(ty, c);
                }
            }
            Packet::RpcMessage(r) if Some(r.entity) == self.own && names.get(r.name_id) == "updateloot" => {
                if let Ok(u) = PlayerUpdateLoot::decode(&r.args, Limits::NONE)
                    && !u.containers.is_empty()
                {
                    self.loot = u.containers.iter().map(|c| c.uid.0).collect();
                    self.items.retain(|_, r| r.container < LOOT);
                    for (k, c) in u.containers.iter().enumerate() {
                        self.add_items(LOOT + k, c);
                    }
                }
            }
            _ => {}
        }
    }

    fn entity(&mut self, e: &Entity) {
        let Some(n) = &e.base_networkable else {
            return;
        };
        let pos = e
            .base_entity
            .as_ref()
            .map_or([0.0; 3], |b| [b.pos.x, b.pos.y, b.pos.z]);
        let parent = e.parent.as_ref().map_or(0, |p| p.uid.0);
        let item = e
            .world_item
            .as_ref()
            .and_then(|w| w.item.as_ref())
            .map_or((0, 0), |i| (i.itemid, i.amount));
        let owner = corpse_owner(e);
        self.ents.insert(
            n.uid.0,
            Ent {
                prefab: n.prefab_id,
                pos,
                parent,
                item,
                owner,
            },
        );
        if let Some(bp) = &e.base_player {
            self.players.insert(bp.userid, n.uid.0);
        }
        let Some(bp) = e.base_player.as_ref().filter(|b| crate::plan::is_own(b, self.userid)) else {
            return;
        };
        self.own = Some(n.uid.0);
        if let Some(inv) = &bp.inventory {
            for (ty, c) in [&inv.inv_main, &inv.inv_belt, &inv.inv_wear]
                .into_iter()
                .enumerate()
            {
                if let Some(c) = c {
                    self.container(ty, c);
                }
            }
        }
    }

    fn container(&mut self, ty: usize, c: &ItemContainer) {
        self.containers[ty] = c.uid.0;
        self.items.retain(|_, r| r.container != ty);
        self.add_items(ty, c);
    }

    fn add_items(&mut self, ty: usize, c: &ItemContainer) {
        for i in &c.contents {
            self.items.insert(
                i.uid.0,
                ItemRole {
                    container: ty,
                    slot: i.slot,
                    itemid: i.itemid,
                    held: i.held_entity.0,
                    contents: i.contents.as_ref().map_or(0, |c| c.uid.0),
                },
            );
        }
    }

    /// The `entity.spawn` this view's k-th spawn of `name` named, k from `other`'s `id`: the same
    /// admin command on both sides, so ids map across even where neither stream shows the entity.
    pub fn same_spawn(&self, other: &View, id: u64) -> Option<u64> {
        let i = other.spawned.iter().position(|(_, v)| *v == id)?;
        let name = &other.spawned[i].0;
        let k = other.spawned[..i].iter().filter(|(n, _)| n == name).count();
        self.spawned.iter().filter(|(n, _)| n == name).nth(k).map(|(_, v)| *v)
    }

    /// The item whose held entity is `id`.
    pub fn item_holding(&self, id: u64) -> Option<(u64, ItemRole)> {
        self.items
            .iter()
            .find(|(_, r)| r.held == id && id != 0)
            .map(|(&u, &r)| (u, r))
    }

    /// The item whose contents are the container `id`: a worn backpack, a recorder.
    pub fn item_containing(&self, id: u64) -> Option<ItemRole> {
        self.items.values().find(|r| r.contents == id && id != 0).copied()
    }
}
