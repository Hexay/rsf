//! IndustrialConveyor's filters: `ItemFilter`, the parsed lookups, `CheckIfAnyInputPassesFilters`
//! and its buffers.

use std::collections::HashMap;

use rsf_proto::generated::protobuf::IndustrialConveyorItemFilter as ProtoFilter;

use super::storage::Storage;
use crate::item::container::ItemContainer;
use crate::item::{Item, bp_target};
use crate::truth::ItemDefinitions;

/// `ConveyorMode`.
pub const ANY: i32 = 0;
pub const AND: i32 = 1;
pub const NOT: i32 = 2;

/// `ItemCategory` by name, in enum order.
pub const CATEGORIES: [&str; 18] = [
    "Weapon", "Construction", "Items", "Resources", "Attire", "Tool", "Medical", "Food", "Ammunition", "Traps", "Misc", "All", "Common", "Component", "Search", "Favourite",
    "Electrical", "Fun",
];

/// `IndustrialConveyor.ItemFilter` (`target_item` = the definition's itemid).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ItemFilter {
    pub target_item: Option<i32>,
    pub target_category: Option<i32>,
    pub max_amount_in_output: i32,
    pub buffer_amount: i32,
    pub min_amount_in_input: i32,
    pub is_blueprint: bool,
}

impl ItemFilter {
    /// port: IndustrialConveyor.ItemFilter..ctor(ProtoBuf.IndustrialConveyor.ItemFilter)
    #[crate::probe::hit]
    pub fn from_proto(defs: &ItemDefinitions, p: &ProtoFilter) -> Self {
        Self {
            target_item: defs.get(p.item_def).map(|d| d.itemid),
            target_category: (p.item_category >= 0).then_some(p.item_category),
            max_amount_in_output: p.max_amount_in_destination,
            buffer_amount: p.buffer_amount,
            min_amount_in_input: p.retain_minimum,
            is_blueprint: p.is_blueprint == 1,
        }
    }

    /// port: IndustrialConveyor.ItemFilter.CopyTo
    #[crate::probe::hit]
    pub fn to_proto(&self) -> ProtoFilter {
        ProtoFilter {
            item_def: self.target_item.unwrap_or(0),
            item_category: self.target_category.unwrap_or(-1),
            max_amount_in_destination: self.max_amount_in_output,
            is_blueprint: self.is_blueprint as i32,
            buffer_amount: self.buffer_amount,
            retain_minimum: self.min_amount_in_input,
            ..Default::default()
        }
    }
}

/// `ItemDefinition.category` as `ItemCategory`.
pub fn category(defs: &ItemDefinitions, itemid: i32) -> Option<i32> {
    let c = &defs.get(itemid)?.category;
    CATEGORIES.iter().position(|n| n == c).map(|i| i as i32)
}

fn redirect(defs: &ItemDefinitions, itemid: i32) -> Option<i32> {
    defs.get(itemid).and_then(|d| d.redirect_of)
}

/// `(filter, index)` lookups the parse builds.
#[derive(Debug, Clone, Default)]
pub struct Lookups {
    item: HashMap<i32, (ItemFilter, usize)>,
    category: HashMap<i32, (ItemFilter, usize)>,
    blueprint: HashMap<i32, (ItemFilter, usize)>,
}

/// port: IndustrialConveyor.RunConveyor's ParseFilter — the first filter per key wins.
#[crate::probe::hit]
pub fn parse(filters: &[ItemFilter]) -> Lookups {
    let mut l = Lookups::default();
    for (i, f) in filters.iter().enumerate() {
        if let Some(t) = f.target_item.filter(|_| !f.is_blueprint) {
            l.item.entry(t).or_insert((*f, i));
        }
        if let Some(c) = f.target_category {
            l.category.entry(c).or_insert((*f, i));
        }
        if let Some(t) = f.target_item.filter(|_| f.is_blueprint) {
            l.blueprint.entry(t).or_insert((*f, i));
        }
    }
    l
}

/// port: IndustrialConveyor.FilterHasItem
#[crate::probe::hit]
pub fn filter_has_item(l: &Lookups, defs: &ItemDefinitions, item: &Item) -> Option<(ItemFilter, usize)> {
    let hit = l.item.get(&item.itemid).or_else(|| redirect(defs, item.itemid).and_then(|r| l.item.get(&r)));
    let hit = hit.or_else(|| category(defs, item.itemid).and_then(|c| l.category.get(&c)));
    hit.or_else(|| (bp_target(item) != 0).then(|| l.blueprint.get(&bp_target(item))).flatten()).copied()
}

/// port: IndustrialConveyor.FilterMatches
#[crate::probe::hit]
pub fn filter_matches(defs: &ItemDefinitions, f: &ItemFilter, item: &Item) -> bool {
    let bp = bp_target(item);
    (bp != 0 && f.is_blueprint && f.target_item == Some(bp))
        || (f.target_item == Some(item.itemid) && !f.is_blueprint)
        || (f.target_item.is_some() && redirect(defs, item.itemid) == f.target_item)
        || (f.target_category.is_some() && category(defs, item.itemid) == f.target_category)
}

/// port: IndustrialConveyor.RunConveyor's FilterMatchItem
#[crate::probe::hit]
pub fn filter_match_item(f: &ItemFilter, item: &Item) -> bool {
    let bp = bp_target(item);
    f.target_item.is_some() && (f.target_item == Some(item.itemid) || ((bp != 0) == f.is_blueprint && f.target_item == Some(bp)))
}

/// `ActiveBufferTransfer`s.
pub type Buffers = Vec<(ItemFilter, i32)>;

/// port: IndustrialConveyor.GetBufferRemainingForFilter
#[crate::probe::hit]
pub fn buffer_remaining(b: &Buffers, f: &ItemFilter) -> i32 {
    b.iter().find(|(g, _)| g == f).map_or(0, |(_, r)| *r)
}

/// port: IndustrialConveyor.DeductBufferRemaining
#[crate::probe::hit]
pub fn deduct_buffer_remaining(b: &mut Buffers, f: &ItemFilter, amount: i32) {
    let mut k = b.len() as i32 - 1;
    while k >= 0 {
        let i = k as usize;
        if b[i].0 == *f {
            b[i].1 -= amount;
            if b[i].1 <= 0 {
                b.remove(i);
                k -= 1;
            }
        }
        k -= 1;
    }
}

/// An input's container and output range, `None` without a container.
pub type Input<'a> = Option<(&'a ItemContainer, (i32, i32))>;

/// port: IndustrialConveyor.GetItemToMove without a target container (no filters: the first
/// item in the output range).
#[crate::probe::hit]
fn any_item_to_move(input: Input) -> bool {
    input.is_some_and(|(c, (lo, hi))| c.items.iter().any(|i| (lo..=hi).contains(&i.position)))
}

/// port: IndustrialConveyor.CheckIfAnyInputPassesFilters
#[crate::probe::hit]
pub fn check_if_any_input_passes_filters(defs: &ItemDefinitions, filters: &[ItemFilter], mode: i32, buffers: &mut Buffers, inputs: &[Input]) -> bool {
    if filters.is_empty() {
        return inputs.iter().any(|i| any_item_to_move(*i));
    }
    let mut num = 0;
    let num2 = if mode == AND { buffers.len() } else { 0 };
    for f in filters {
        let mut num3 = 0;
        let mut num4 = 0;
        for &(c, (lo, hi)) in inputs.iter().flatten() {
            for item in c.items.iter().filter(|i| (lo..=hi).contains(&i.position)) {
                if filter_matches(defs, f, item) == (mode == NOT) {
                    continue;
                }
                if f.buffer_amount > 0 {
                    num3 += item.amount;
                    if buffer_remaining(buffers, f) > 0 {
                        num += 1;
                        break;
                    }
                    if num3 >= f.buffer_amount + f.min_amount_in_input {
                        if mode != AND {
                            buffers.push((*f, f.buffer_amount));
                        }
                        num += 1;
                        break;
                    }
                }
                if f.min_amount_in_input > 0 {
                    num4 += item.amount;
                    if num4 > f.min_amount_in_input + f.buffer_amount {
                        num += 1;
                        break;
                    }
                }
                if f.buffer_amount == 0 && f.min_amount_in_input == 0 {
                    num += 1;
                    break;
                }
            }
            if (mode == ANY || mode == NOT) && num > 0 {
                return true;
            }
            if f.min_amount_in_input > 0 {
                num4 = 0;
            }
        }
        if buffer_remaining(buffers, f) > 0 && num3 == 0 {
            buffers.retain(|(g, _)| g != f);
        }
    }
    if mode == AND && num > 0 && (num == filters.len() || num == num2) {
        if num2 == 0 {
            buffers.extend(filters.iter().map(|f| (*f, f.buffer_amount)));
        }
        return true;
    }
    false
}

/// The inputs' containers and output ranges, in `splitInputs` order.
pub fn inputs<'w>(world: &'w bevy_ecs::world::World, list: &[(Option<Storage>, i32)]) -> Vec<Input<'w>> {
    list.iter()
        .map(|(s, slot)| {
            let s = s.as_ref()?;
            let c = &world.get::<crate::loot::LootInventory>(s.container?)?.0;
            Some((c, super::storage::output_slot_range(world, s, *slot)))
        })
        .collect()
}
