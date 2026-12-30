//! Items and containers: `Item`, `ItemContainer` and the move/split/stack rules of
//! Assembly-CSharp/Item.cs + ItemContainer.cs, over plain data so every operation is a unit test.
//! The player-side wiring (uids, held entities, RPCs, network updates) is `entity::inventory`.

pub mod container;
pub mod container_log;
pub mod contents;
pub mod cooking;
pub mod gate;
pub mod give;
pub mod graph;
pub mod load;
pub mod moves;
pub mod note;
pub mod removes;
pub mod save;
pub mod sort;
pub mod take;

pub use container::ItemContainer;
use rsf_proto::generated::protobuf::{Item as ProtoItem, ItemInstanceData};

use crate::math::cast::MonoClamp;

/// `ItemContainer.Flag`.
pub mod container_flags {
    pub const IS_PLAYER: i32 = 1;
    pub const CLOTHING: i32 = 2;
    pub const BELT: i32 = 4;
    pub const IS_LOCKED: i32 = 0x10;
    pub const NO_ITEM_INPUT: i32 = 0x80;
}

/// `Item.Flag`, the ones the item code reads.
pub mod item_flags {
    pub const IS_ON: i32 = 2;
    pub const IS_LOCKED: i32 = 8;
}

/// `ItemOwnershipShare`; `None` is a null string, which protobuf leaves out (an empty one it writes).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ownership {
    pub username: Option<String>,
    pub reason: Option<String>,
    pub amount: i32,
}

impl Ownership {
    /// `amount` more under these strings: on their share, else as a new last one.
    pub(crate) fn add_to(&self, shares: &mut Vec<Ownership>, amount: i32) {
        if let Some(s) = shares.iter_mut().find(|s| s.username == self.username && s.reason == self.reason) {
            s.amount += amount;
        } else if amount > 0 {
            shares.push(Ownership { amount, ..self.clone() });
        }
    }
}

/// `ItemOwnershipPhrases.BornPhrase.token`.
pub const OWNERSHIP_BORN: &str = "ownership.born";
/// `ItemOwnershipPhrases.SpawnedPhrase.token`.
pub const OWNERSHIP_SPAWNED: &str = "ownership.spawned";

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// `Item.uid` (`Net.sv.TakeUID`).
    pub uid: u64,
    pub itemid: i32,
    pub amount: i32,
    /// `position`: the slot in its container.
    pub position: i32,
    pub flags: i32,
    /// `(condition, maxCondition)` when the definition has a condition.
    pub condition: Option<(f32, f32)>,
    pub skin: u64,
    /// `heldEntity` net id, 0 for none.
    pub held_entity: u64,
    /// `ownershipShares`; `None` when the definition does not support ownership.
    pub ownership: Option<Vec<Ownership>>,
    /// The definition's `stackable` (cached: every stack rule reads it).
    pub stackable: i32,
    /// `instanceData`; the client dereferences it for food (ItemModFoodSpoiling) unconditionally.
    /// Boxed: `Item` travels in `Result<_, Item>` (clippy `result_large_err`).
    pub instance_data: Option<Box<ItemInstanceData>>,
    /// `Item.Save`'s `ammoCount`: a gun's magazine contents + 1 (`guns::magazine`), else 0.
    pub ammo_count: i32,
    /// What a loaded item carries that the server does not simulate (`name`, `text`,
    /// `removetime` …), written back by `Item.Save` (`item::save`).
    pub unmodelled: Option<Box<ProtoItem>>,
    /// `contents`: the item's own container (`ItemModContainer`, `item::contents`).
    pub contents: Option<Box<ItemContainer>>,
    /// `cookTimeLeft` (ItemModCookable/ItemModCompostable.OnItemCreated; saved as `cooktime`).
    pub cook_time: f32,
    /// `fuel` (ItemModBurnable.OnItemCreated: the fuel amount; not saved).
    pub fuel: f32,
}

/// `Item.blueprintTarget` (0: not a blueprint).
pub fn bp_target(i: &Item) -> i32 {
    i.instance_data.as_ref().map_or(0, |d| d.blueprint_target)
}

/// The `instanceData` of a new item; no item has both mods.
fn created_data(def: &crate::truth::ItemDefinition) -> Option<ItemInstanceData> {
    // port: ItemModFoodSpoiling.OnItemCreated (the work queue: clocks::spoil), ItemModSetFrequency.OnItemCreated
    let food = def.spoil_hours.map(|h| ItemInstanceData { data_float: 3600.0 * h, ..Default::default() });
    food.or_else(|| Some(ItemInstanceData { data_int: def.default_frequency?, ..Default::default() }))
}

impl Item {
    /// port: ItemManager.Create — amount, skin, full condition (`foundCondition` 1..1 for
    /// what the server creates here) and ownership tracking (`SupportsItemOwnership`: stack 1,
    /// `stackable_item_ownership` is off by default).
    #[crate::probe::hit]
    pub fn new(uid: u64, def: &crate::truth::ItemDefinition, amount: i32, skin: u64) -> Self {
        Self {
            uid,
            itemid: def.itemid,
            amount,
            position: 0,
            flags: 0,
            condition: def.max_condition.map(|m| (m, m)),
            skin,
            held_entity: 0,
            ownership: (def.stackable == 1).then(Vec::new),
            stackable: def.stackable,
            instance_data: created_data(def).map(Box::new),
            ammo_count: 0,
            unmodelled: None,
            contents: None,
            cook_time: def.created_cook_time,
            fuel: def
                .base
                .as_ref()
                .and_then(|b| b.burnable.as_ref())
                .map_or(0.0, |b| b.fuel_amount),
        }
    }

    pub fn has_flag(&self, f: i32) -> bool {
        self.flags & f != 0
    }

    /// The state `Item.Remove` leaves: no amount, no slot; the container lists it until DoRemoves.
    pub fn set_removed(&mut self) {
        self.amount = 0;
        self.position = -1;
    }

    /// port: Item.IsValid — `removeTime` isn't kept: a listed item has a slot, a removed one doesn't.
    #[crate::probe::hit]
    pub fn is_valid(&self) -> bool {
        self.amount != 0 || self.position != -1
    }

    /// port: Item.isBroken —a conditioned item at zero condition.
    #[crate::probe::hit]
    pub fn is_broken(&self) -> bool {
        self.condition.is_some_and(|(c, _)| c <= 0.0)
    }

    /// port: Item.LoseCondition — `(dirty, broke)`: the setter clamps to `[0, max]` and marks the
    /// item dirty only when the unclamped value's ceiling changes; it breaks on reaching zero.
    #[crate::probe::hit]
    pub fn lose_condition(&mut self, amount: f32) -> (bool, bool) {
        let Some((cond, max)) = self.condition.as_mut() else {
            return (false, false);
        };
        let old = *cond;
        let value = old - amount;
        *cond = value.mono_clamp(0.0, *max);
        (value.ceil() != old.ceil(), *cond <= 0.0 && *cond < old)
    }

    /// port: Item.SetItemOwnership(string,string)
    #[crate::probe::hit]
    pub fn set_ownership(&mut self, username: &str, reason: &str) {
        self.set_ownership_share(&Ownership { username: Some(username.into()), reason: Some(reason.into()), amount: 0 });
    }

    /// port: Item.SetItemOwnership(ItemOwnershipShare) — by its strings; the item's own amount.
    #[crate::probe::hit]
    pub fn set_ownership_share(&mut self, share: &Ownership) {
        if let Some(shares) = self.ownership.as_mut() {
            shares.clear();
        }
        self.add_ownership(share, self.amount);
    }

    /// port: Item.AddItemOwnership(string,string,int) — the strings of `share`.
    #[crate::probe::hit]
    pub fn add_ownership(&mut self, share: &Ownership, amount: i32) {
        if let Some(shares) = self.ownership.as_mut() {
            share.add_to(shares, amount);
        }
    }

    /// port: Item.TakeOwnershipShare — the first share, its amount already decremented (as
    /// vanilla returns it); the share leaves the item at zero.
    #[crate::probe::hit]
    pub fn take_ownership_share(&mut self) -> Option<Ownership> {
        let shares = self.ownership.as_mut().filter(|s| !s.is_empty())?;
        shares[0].amount -= 1;
        let taken = shares[0].clone();
        if taken.amount <= 0 {
            shares.remove(0);
        }
        Some(taken)
    }

    /// port: Item.MigrateItemOwnership → TransferOwnership — newest shares move first.
    #[crate::probe::hit]
    pub fn migrate_ownership(&mut self, target: &mut Item, mut amount: i32) {
        if self.ownership.is_none() || target.ownership.is_none() {
            return;
        }
        let shares = self
            .ownership
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        let mut kept = shares;
        let mut i = kept.len();
        while i > 0 && amount > 0 {
            i -= 1;
            let n = kept[i].amount.min(amount);
            target.add_ownership(&kept[i], n);
            amount -= n;
            kept[i].amount -= n;
            if kept[i].amount == 0 {
                kept.remove(i);
            }
        }
        self.ownership = Some(kept);
    }

    /// Item.MoveToContainer's stacking step: food keeps the shorter times of the stack and `added`.
    pub fn keep_shorter_times(&mut self, defs: &crate::truth::ItemDefinitions, added: &Item) {
        if defs.get(self.itemid).is_some_and(|d| d.spoil_hours.is_some())
            && let (Some(a), Some(b)) = (self.instance_data.as_mut(), added.instance_data.as_ref())
        {
            a.data_float = a.data_float.min(b.data_float);
            a.refrigerated_seconds = a.refrigerated_seconds.min(b.refrigerated_seconds);
        }
    }

    /// port: Item.CanStack — `self` is the stack (its `MaxStackable()` = `max`), `b` the incoming
    /// item. TODO(exact): name, iconImageId, IsOn, level-3 blueprints, BlockStackFoodItem.
    #[crate::probe::hit]
    pub fn can_stack(&self, defs: &crate::truth::ItemDefinitions, max: i32, b: &Item) -> bool {
        let full = |i: &Item| {
            let max = defs.get(i.itemid).and_then(|d| d.max_condition);
            i.condition.is_none_or(|(c, _)| Some(c) == max)
        };
        let genes = |i: &Item| i.instance_data.as_ref().map_or(-1, |d| d.data_int);
        let sign = defs.get(self.itemid).is_some_and(|d| d.associated.is_some_and(|a| a.sign));
        let painted = |i: &Item| sign && i.instance_data.as_ref().is_some_and(|d| d.sub_entity.0 != 0);
        self.uid != b.uid
            && !painted(self)
            && !painted(b)
            && (genes(self) == genes(b) || !defs.get(self.itemid).is_some_and(|d| d.genetics))
            && max > 1
            && b.stackable > 1
            && self.itemid == b.itemid
            && full(self)
            && full(b)
            && (bp_target(self) == 0 || bp_target(self) == bp_target(b))
            && self.skin == b.skin
    }
}
