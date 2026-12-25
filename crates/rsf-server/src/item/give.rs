//! Creating stacks and placing new items: `Item.SplitItem`, `PlayerInventory.GiveItem`.

use rsf_proto::generated::protobuf::{Item as ProtoItem, ItemInstanceData};

use super::moves::{BELT, Containers, MAIN, MoveOpts, Moving, WEAR};
use super::container::{Accept, BACKPACK_SLOT};
use super::{Item, ItemContainer, bp_target};
use crate::clocks::refrigeration::{IN_REFRIGERATED_CONTAINER, REFRIGERATED};
use crate::truth::{ItemDefinition, ItemDefinitions};
use crate::truth::items::def_flags;

impl Containers {
    /// [`split_item`] on item `uid`, no plugin answer.
    pub fn split(&mut self, defs: &ItemDefinitions, uid: u64, n: i32, new_uid: u64) -> Option<Item> {
        self.split_with(defs, uid, n, new_uid, None)
    }

    /// [`split_item`] on item `uid`.
    pub fn split_with(&mut self, defs: &ItemDefinitions, uid: u64, n: i32, new_uid: u64, answer: Option<&SplitAnswer>) -> Option<Item> {
        let (c, i) = self.find(uid)?;
        let out = split_item(defs, &mut self.0[c].items[i], n, new_uid, answer)?;
        self.0[c].dirty = true;
        Some(out)
    }
}

/// `PlayerInventory.GiveItemOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiveOptions {
    None,
    BackpackOverflow,
}

/// A plugin's OnItemSplit answer: the source's amount after the call and the item it returned.
#[derive(Clone, Debug)]
pub struct SplitAnswer {
    pub source_amount: i32,
    pub itemid: i32,
    pub amount: i32,
    pub skin: u64,
    pub condition: Option<(f32, f32)>,
}

impl SplitAnswer {
    /// The returned item under `uid`.
    pub fn part(&self, defs: &ItemDefinitions, uid: u64) -> Option<Item> {
        let mut out = Item::new(uid, defs.get(self.itemid)?, self.amount, self.skin);
        out.condition = self.condition.or(out.condition);
        Some(out)
    }

    /// A loot move's source after its part was placed with `rest` left over (vanilla puts that
    /// back on the source): `kept` + `rest`, `kept` = this answer's or vanilla's `amount - take`.
    pub fn source_after(answer: Option<&Self>, amount: i32, take: i32, rest: i32) -> i32 {
        answer.map_or(amount - take, |a| a.source_amount) + rest
    }
}

/// port: Item.SplitItem on `src` — `n` off the stack as a new item (`new_uid`), ownership
/// migrated; `answer` (OnItemSplit past the amount checks) replaces the split.
#[crate::probe::hit]
pub fn split_item(defs: &ItemDefinitions, src: &mut Item, n: i32, new_uid: u64, answer: Option<&SplitAnswer>) -> Option<Item> {
    if n <= 0 || n >= src.amount {
        return None;
    }
    if let Some(a) = answer {
        src.amount = a.source_amount;
        return a.part(defs, new_uid);
    }
    let def = defs.get(src.itemid)?;
    src.amount -= n;
    let mut out = Item::new(new_uid, def, n, src.skin);
    src.migrate_ownership(&mut out, n);
    split_data(def, src, &mut out);
    Some(out)
}

/// What Item.SplitItem copies onto the new item: blueprint target, name, icon, genes, a food's spoiling. No other flag.
/// TODO(exact): a level 3 blueprint's `dataInt` and `IsOn` (no stackable item with one has a `dataInt`).
pub fn split_data(def: &ItemDefinition, src: &Item, out: &mut Item) {
    let target = bp_target(src);
    if target != 0 {
        out.instance_data.get_or_insert_with(Box::default).blueprint_target = target;
    }
    if let Some(u) = src.unmodelled.as_ref().filter(|u| u.name.is_some() || u.icon_image_id != 0) {
        out.unmodelled = Some(Box::new(ProtoItem { name: u.name.clone(), icon_image_id: u.icon_image_id, ..Default::default() }));
    }
    let Some(data) = src.instance_data.as_ref() else { return };
    if def.genetics && data.data_int != 0 {
        out.instance_data = Some(Box::new(ItemInstanceData { data_int: data.data_int, ..Default::default() }));
    }
    if def.spoil_hours.is_some() {
        out.instance_data = Some(Box::new(ItemInstanceData {
            data_float: data.data_float,
            refrigerated_seconds: data.refrigerated_seconds,
            ..Default::default()
        }));
        out.flags |= src.flags & (REFRIGERATED | IN_REFRIGERATED_CONTAINER);
    }
}

impl Containers {

    /// port: PlayerInventory.GiveItem(Item,ItemMoveModifier,ItemContainer,GiveItemOptions) — the
    /// given container, then main, the worn backpack (`BackpackOverflow`), the belt.
    #[crate::probe::hit]
    pub fn give(
        &mut self,
        defs: &ItemDefinitions,
        item: Item,
        container: Option<usize>,
    ) -> Result<(), Item> {
        self.give_gated(defs, item, container, false, GiveOptions::None, &mut super::gate::Gate::open())
    }

    /// [`Self::give`] asking `gate` (CanAcceptItem) at each container; `dropped`: the item is
    /// still a world item (`Item.IsDroppedInWorld`, WorldItem.Pickup).
    pub fn give_gated(
        &mut self,
        defs: &ItemDefinitions,
        item: Item,
        container: Option<usize>,
        dropped: bool,
        options: GiveOptions,
        gate: &mut super::gate::Gate,
    ) -> Result<(), Item> {
        let container = container.or_else(|| self.ideal_pickup_container(defs, &item, dropped, gate));
        let mut into = |cs: &mut Self, item, to| cs.move_to_container_gated(defs, Moving::Loose(item), to, -1, MoveOpts::default(), gate).map(|_| ());
        let mut item = item;
        for to in container.into_iter().chain([MAIN]) {
            match into(self, item, to) {
                Ok(()) => return Ok(()),
                Err(back) => item = back,
            }
        }
        if options == GiveOptions::BackpackOverflow {
            match self.with_backpack(item, |cs, item| into(cs, item, 0)) {
                Ok(()) => return Ok(()),
                Err(back) => item = back,
            }
        }
        into(self, item, BELT)
    }

    /// `f` on the worn backpack's contents (PlayerInventory.GetBackpackWithInventory) as container
    /// 0 of their own `Containers`; the item back when none is worn.
    fn with_backpack(&mut self, item: Item, f: impl FnOnce(&mut Self, Item) -> Result<(), Item>) -> Result<(), Item> {
        let wear = &mut self.0[WEAR];
        let Some(i) = wear.slot(BACKPACK_SLOT) else { return Err(item) };
        let Some(contents) = wear.items[i].contents.take() else { return Err(item) };
        let none = || ItemContainer::server_initialize(0, 0, 0, 0, Accept::Any);
        let mut inside = Self([*contents, none(), none()]);
        let out = f(&mut inside, item);
        let [contents, ..] = inside.0;
        wear.items[i].contents = Some(Box::new(contents));
        out
    }

    /// port: PlayerInventory.GetIdealPickupContainer — existing stacks; a dropped `equipOnPickup`
    /// wearable to the wear container (main, else belt, beside a worn shield or a filled
    /// backpack); then the belt for usable items. No `tryWearClothing` (no Alt-modifier give).
    #[crate::probe::hit]
    fn ideal_pickup_container(&self, defs: &ItemDefinitions, item: &Item, dropped: bool, gate: &mut super::gate::Gate) -> Option<usize> {
        if gate.max_stack_loose(item) > 1 {
            for c in [BELT, MAIN] {
                if self.0[c].items.iter().any(|i| i.itemid == item.itemid) {
                    return Some(c);
                }
            }
        }
        let def = defs.get(item.itemid)?;
        if dropped && def.wear.as_ref().is_some_and(|w| w.equip_on_pickup) {
            let wear = &self.0[WEAR];
            let main = &self.0[MAIN];
            let backpack = wear.slot(7).map(|i| &wear.items[i]);
            let beside = def.shield && backpack.is_some_and(|b| defs.get(b.itemid).is_some_and(|d| d.shield))
                || backpack.is_some_and(|b| item_volume(defs, b) > main.volume) && item_volume(defs, item) <= main.volume;
            return Some(match (beside, main.is_full()) {
                (false, _) => WEAR,
                (true, false) => MAIN,
                (true, true) => BELT,
            });
        }
        let usable = def.usable || def.has_flag(def_flags::PRIORITIZE_BELT);
        (usable && !def.has_flag(def_flags::NOT_STRAIGHT_TO_BELT)).then_some(BELT)
    }
}

/// port: Item.GetItemVolume
#[crate::probe::hit]
fn item_volume(defs: &ItemDefinitions, item: &Item) -> i32 {
    let Some(def) = defs.get(item.itemid) else {
        return 0;
    };
    let filled = def.has_flag(def_flags::BACKPACK) && item.contents.as_ref().is_some_and(|c| !c.items.is_empty());
    filled.then(|| def.wear.as_ref()?.backpack_filled_volume).flatten().unwrap_or(def.volume)
}
