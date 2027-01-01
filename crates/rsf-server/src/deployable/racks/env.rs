//! The engine side of `rsf_deploy::racks` (docs/server/DEPLOYABLES.md § Racks): truth racks.json,
//! items as the ports read them, moves between a rack's or mannequin's inventory, a player's
//! containers and a loose hand (`RemoveFromContainer`), held entities following.

use std::path::PathBuf;
use std::sync::Mutex;

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::racks::RackItem;
use rsf_deploy::racks::defs::{self, RackTruth};

use crate::deployable::farm::bench::loot_dirty;
use crate::entity::held_parent::{on_entered_loot, on_given_to_player, on_left_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player_inv_events::on_clothing_changed;
use crate::entity::world_item;
use crate::farming::entity_of;
use crate::item::Item;
use crate::item::moves::{MoveOpts, Moving, WEAR};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;
use crate::truth::items::def_flags::BACKPACK;

pub struct WorldEnv<'w> {
    pub world: &'w mut World,
    /// Items taken out and not yet placed, with where they came from.
    pub loose: Vec<(Item, Loc)>,
}

/// Where an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loc {
    Loose,
    /// A storage inventory (`LootInventory`).
    In(Entity),
    /// A player's container (`moves::MAIN`/`BELT`/`WEAR`).
    Player(Entity, usize),
}

impl<'w> WorldEnv<'w> {
    pub fn new(world: &'w mut World) -> Self {
        Self { world, loose: Vec::new() }
    }

    pub fn entity(&self, id: u64) -> Option<Entity> {
        entity_of(self.world, id)
    }

    pub fn truth(&self) -> &'static RackTruth {
        truth(self.world)
    }

    pub fn rack_item(&self, i: &Item) -> RackItem {
        let defs = self.world.resource::<ItemDefinitions>();
        RackItem {
            uid: i.uid,
            itemid: i.itemid,
            position: i.position,
            condition_normalized: i.condition.map_or(1.0, |(c, m)| c / m),
            backpack: defs.get(i.itemid).is_some_and(|d| d.has_flag(BACKPACK)),
            backpack_mod: self.truth().backpack_mod.contains(&i.itemid),
            contents: i.contents.as_ref().map_or(0, |c| c.items.len() as i32),
        }
    }

    /// Item uids are unique: the first container holding `uid` is the one.
    pub fn locate(&mut self, uid: u64) -> Option<Loc> {
        if self.loose.iter().any(|(i, _)| i.uid == uid) {
            return Some(Loc::Loose);
        }
        let mut q = self.world.query::<(Entity, &LootInventory)>();
        if let Some(e) = q.iter(self.world).find_map(|(e, c)| c.0.find(uid).map(|_| e)) {
            return Some(Loc::In(e));
        }
        let mut q = self.world.query::<(Entity, &PlayerInventory)>();
        q.iter(self.world).find_map(|(e, inv)| inv.containers.find(uid).map(|(c, _)| Loc::Player(e, c)))
    }

    pub fn item_of(&mut self, uid: u64) -> Option<Item> {
        match self.locate(uid)? {
            Loc::Loose => self.loose.iter().find(|(i, _)| i.uid == uid).map(|(i, _)| i.clone()),
            Loc::In(e) => self.world.get::<LootInventory>(e).and_then(|c| c.0.find(uid).map(|i| c.0.items[i].clone())),
            Loc::Player(p, _) => self.world.get::<PlayerInventory>(p).and_then(|inv| inv.containers.item(uid).cloned()),
        }
    }

    /// `RemoveFromContainer` (the held entity leaves the player when the item's next place is
    /// known: `put`, `give`, `drop_from`).
    pub fn take(&mut self, uid: u64) -> Option<(Item, Loc)> {
        let loc = self.locate(uid)?;
        let item = match loc {
            Loc::Loose => {
                let p = self.loose.iter().position(|(i, _)| i.uid == uid)?;
                return Some(self.loose.remove(p));
            }
            Loc::In(e) => {
                let item = self.world.get_mut::<LootInventory>(e)?.0.remove(uid)?;
                loot_dirty(self.world, e);
                item
            }
            Loc::Player(p, c) => {
                let item = self.world.get_mut::<PlayerInventory>(p)?.containers.0[c].remove(uid)?;
                if c == WEAR {
                    on_clothing_changed(self.world, p);
                }
                item
            }
        };
        Some((item, loc))
    }

    /// `MoveToContainer(container.inventory, slot)` of a taken item; the item back when refused.
    pub fn put(&mut self, mut item: Item, container: Entity, slot: i32) -> Result<(), Item> {
        let ok = self.world.get::<LootInventory>(container).is_some_and(|c| {
            !c.0.is_full() && (slot < 0 || !c.0.slot_taken(slot)) && c.0.can_accept_item(self.world.resource::<ItemDefinitions>(), &item, slot)
        });
        if !ok || !crate::plugins::item_hooks::accepts_into(self.world, container, &item, slot, None) {
            return Err(item);
        }
        item.position = slot;
        on_entered_loot(self.world, &mut item, Some(container));
        let res = match self.world.get_mut::<LootInventory>(container) {
            Some(mut c) => c.0.insert(item),
            None => Err(item),
        };
        if res.is_ok() {
            loot_dirty(self.world, container);
        }
        res
    }

    /// `MoveToContainer(player container, slot)` of a taken item; the item back when refused.
    pub fn give(&mut self, item: Item, player: Entity, to: usize, slot: i32) -> Result<(), Item> {
        let uid = item.uid;
        let into = self.world.get::<PlayerInventory>(player).map_or(0, |inv| inv.containers.0[to].uid);
        if !crate::plugins::item_hooks::can_accept_item(self.world, into, &item, slot, Some(player)) {
            return Err(item);
        }
        let res = self.world.resource_scope(|world, defs: Mut<ItemDefinitions>| match world.get_mut::<PlayerInventory>(player) {
            Some(mut inv) => inv.containers.move_to_container(&defs, Moving::Loose(item), to, slot, MoveOpts::default()).map(|_| ()),
            None => Err(item),
        });
        if res.is_ok() {
            if to == WEAR {
                on_clothing_changed(self.world, player);
            }
            on_given_to_player(self.world, player, uid);
        }
        res
    }

    /// A refused move's item back where it was (`pos`), else in hand.
    pub fn restore(&mut self, mut item: Item, loc: Loc, pos: i32) {
        item.position = pos;
        let back = match loc {
            Loc::Loose => Err(item),
            Loc::In(c) => self.put(item, c, pos),
            Loc::Player(p, c) => self.give(item, p, c, pos),
        };
        if let Err(item) = back {
            self.loose.push((item, loc));
        }
    }

    /// `item.Drop(GetDropPosition(), GetDropVelocity())` of `container`.
    pub fn drop_from(&mut self, container: Entity, mut item: Item) {
        on_left_player(self.world, &mut item);
        let (pos, vel) = crate::loot::drop_point(self.world, container);
        world_item::drop_moving(self.world, item, pos.into(), vel);
    }

    /// Whatever is still in hand when a port returns drops at the container (vanilla never
    /// leaves one loose).
    pub fn finish(mut self, container: Entity) {
        for (item, _) in std::mem::take(&mut self.loose) {
            self.drop_from(container, item);
        }
    }
}

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        self.entity(player).is_some_and(|p| crate::privilege::lookup::can_build(self.world, p))
    }
}

/// racks.json by truth dir, parsed once per process (leaked; tests share it).
static LOADED: Mutex<Vec<(PathBuf, &'static RackTruth)>> = Mutex::new(Vec::new());

/// racks.json of the server's truth dir; empty without it (no item mounts).
pub fn truth(world: &World) -> &'static RackTruth {
    let dir = &world.resource::<crate::config::ServerConfig>().truth;
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, t)) = loaded.iter().find(|(p, _)| p == dir) {
        return t;
    }
    let path = dir.join("racks.json");
    let parsed = match std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(v) => defs::parse(&v),
        None => {
            tracing::warn!("racks: {} missing or unreadable (task truth) — weapon racks refuse every item", path.display());
            RackTruth::default()
        }
    };
    let t: &'static RackTruth = Box::leak(Box::new(parsed));
    loaded.push((dir.clone(), t));
    t
}
