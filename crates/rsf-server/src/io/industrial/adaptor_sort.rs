//! IndustrialStorageAdaptor.ApplySorting and its comparers.

use std::cmp::Ordering;

use crate::math::cast::MonoClamp;

use bevy_ecs::prelude::*;

use super::adaptor::{Adaptor, parent};
use crate::item::Item;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// `SortSettings.SortMode`.
const NAME: i32 = 0;
const COUNT: i32 = 1;
const CONDITION: i32 = 2;
const CATEGORY: i32 = 3;
const CUSTOM: i32 = 4;

/// `ItemCategory` by name.
const CATEGORIES: [&str; 18] = [
    "Weapon", "Construction", "Items", "Resources", "Attire", "Tool", "Medical", "Food", "Ammunition", "Traps", "Misc", "All", "Common", "Component", "Search", "Favourite",
    "Electrical", "Fun",
];

fn slot(x: &Item, y: &Item) -> Ordering {
    x.position.cmp(&y.position)
}

fn then_slot(o: Ordering, x: &Item, y: &Item) -> Ordering {
    if o == Ordering::Equal { slot(x, y) } else { o }
}

fn category(defs: &ItemDefinitions, i: &Item) -> usize {
    defs.get(i.itemid).and_then(|d| CATEGORIES.iter().position(|c| *c == d.category)).unwrap_or(0)
}

/// `bp<target shortname>` for a blueprint, else the shortname (CustomListComparer's key).
fn custom_key(defs: &ItemDefinitions, i: &Item) -> String {
    let bp = i.instance_data.as_ref().map_or(0, |d| d.blueprint_target);
    let name = |id: i32| defs.get(id).map_or(String::new(), |d| d.shortname.clone());
    if bp != 0 { format!("bp{}", name(bp)) } else { name(i.itemid) }
}

/// port: CustomListComparer.Compare — listed before unlisted, unlisted equal.
#[crate::probe::hit]
fn custom(list: &[String], defs: &ItemDefinitions, x: &Item, y: &Item) -> Ordering {
    let at = |i: &Item| {
        let k = custom_key(defs, i);
        list.iter().position(|c| *c == k).map_or(-1, |p| p as i32)
    };
    let (a, b) = (at(x), at(y));
    if a == -1 || b == -1 {
        return if a == b { Ordering::Equal } else if a <= b { Ordering::Greater } else { Ordering::Less };
    }
    a.cmp(&b)
}

/// port: IndustrialStorageAdaptor.CountComparer.Compare — ties by slot.
/// port: IndustrialStorageAdaptor.ConditionComparer.Compare
/// port: IndustrialStorageAdaptor.CategoryComparer.Compare
#[crate::probe::hit]
fn compare(mode: i32, defs: &ItemDefinitions, x: &Item, y: &Item) -> Ordering {
    if x.uid == y.uid {
        return Ordering::Equal;
    }
    match mode {
        COUNT => then_slot(x.amount.cmp(&y.amount), x, y),
        CONDITION => match (x.condition, y.condition) {
            (Some((a, _)), Some((b, _))) => then_slot(a.partial_cmp(&b).unwrap_or(Ordering::Equal), x, y),
            (None, None) => slot(x, y),
            (None, _) => Ordering::Greater,
            (_, None) => Ordering::Less,
        },
        CATEGORY => then_slot(category(defs, x).cmp(&category(defs, y)), x, y),
        _ => unreachable!("sort mode {mode}"),
    }
}

/// port: IndustrialStorageAdaptor.ApplySorting — `Some(changed)` once it sorted and marked the
/// container dirty (under `ignoreRequest`); `None` when it returned before.
#[crate::probe::hit]
pub fn apply_sorting(world: &mut World, e: Entity) -> Option<bool> {
    let settings = world.get::<Adaptor>(e)?.settings.clone().filter(|s| s.enabled)?;
    let p = parent(world, e)?;
    let allow = crate::deployable::ctx::prefab(world, p).and_then(|f| f.fields.storage.as_ref().map(|s| s.allow_sorting)).unwrap_or(false);
    if !allow || world.get::<LootInventory>(p).is_none_or(|c| c.0.items.is_empty()) {
        return None;
    }
    let names = if settings.sort_mode == NAME {
        let items = world.get::<LootInventory>(p)?.0.items.clone();
        Some(super::adaptor_name::keys(world, &items, settings.translate_language.as_deref().unwrap_or(""))?)
    } else {
        None
    };
    let (changed, used_up) = world.resource_scope::<ItemDefinitions, _>(|world, defs| {
        let mut inv = world.get_mut::<LootInventory>(p)?;
        Some(sort_container(&mut inv.0, &settings, &defs, names.as_deref()))
    })?;
    for uid in used_up {
        crate::item::removes::queue_loot(world, p, uid);
    }
    Some(changed)
}

/// ApplySorting's body past its guards: (positions changed, used-up stack sources). `names`: each
/// item's Name sort key (`adaptor_name`), by index.
fn sort_container(c: &mut crate::item::ItemContainer, settings: &rsf_proto::generated::protobuf::SortSettings, defs: &ItemDefinitions, names: Option<&[i32]>) -> (bool, Vec<u64>) {
    let mut used_up = Vec::new();
    if settings.stack {
        let max = |i: &Item| defs.get(i.itemid).map_or(1, |d| d.stackable);
        let open: Vec<usize> = (0..c.items.len()).filter(|&k| c.items[k].amount < max(&c.items[k])).collect();
        for i in 0..c.items.len() {
            let it = &c.items[i];
            if it.amount <= 0 || it.amount >= max(it) {
                continue;
            }
            let Some(&j) = open.iter().find(|&&j| c.items[j].can_stack(defs, max(&c.items[j]), &c.items[i])) else { continue };
            let n = c.items[i].amount.mono_clamp(0, max(&c.items[j]) - c.items[j].amount);
            c.items[j].amount += n;
            if crate::item::take::use_item(&mut c.items[i], n) {
                used_up.push(c.items[i].uid);
            }
        }
    }
    let mut order: Vec<usize> = (0..c.items.len()).collect();
    let items = &c.items;
    let sort = |o: &mut Vec<usize>, f: &mut dyn FnMut(&Item, &Item) -> Ordering| crate::item::sort::introsort(o, &mut |a: &usize, b: &usize| f(&items[*a], &items[*b]));
    if let Some(names) = names.filter(|_| settings.sort_mode == NAME) {
        // port: NameComparer.Compare
        crate::item::sort::introsort(&mut order, &mut |a: &usize, b: &usize| if a == b { Ordering::Equal } else { names[*a].cmp(&names[*b]) });
    } else if settings.sort_mode == CUSTOM {
        sort(&mut order, &mut |x, y| if x.uid == y.uid { Ordering::Equal } else { slot(x, y) });
        sort(&mut order, &mut |x, y| if x.uid == y.uid { Ordering::Equal } else { custom(&settings.custom_list, defs, x, y) });
    } else if (COUNT..=CATEGORY).contains(&settings.sort_mode) {
        let mode = settings.sort_mode;
        sort(&mut order, &mut |x, y| compare(mode, defs, x, y));
    }
    if settings.reverse {
        order.reverse();
    }
    let mut changed = false;
    for (k, &i) in order.iter().enumerate() {
        if c.items[i].position != k as i32 {
            c.items[i].position = k as i32;
            changed = true;
        }
    }
    c.dirty = true;
    (changed, used_up)
}
