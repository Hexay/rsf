//! `ItemModFoodSpoiling.foodSpoilItems` run by ours on the food no recorded job pins (live play,
//! lockstep world checks, captures without ClockTap's spoil records, items ours gave other uids):
//! round-robin, a few food items a frame as vanilla's budget (docs/server/PERSISTENCE.md § Disk form).

use std::collections::{HashMap, VecDeque};

use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use super::pins::Tick;

use super::refrigeration::{Cold, deduct};
use super::spoil::{Holder, Index, each_holder, food_world_items};
use super::spoil_swap::swap;
use crate::base::mailbox::MailboxInput;
use crate::combat::corpse::PlayerCorpse;
use crate::entity::inventory::PlayerInventory;
use crate::entity::world_item::WorldItem;
use crate::item::{Item, ItemContainer};
use crate::loot::{CustomerInventory, LootInventory};
use crate::sim::SimTime;
use crate::vehicle::horse_inventory::HorseInventories;

/// Jobs per frame without recorded ones, outside lockstep (`determinism::unbudgeted`: the whole
/// list once). Vanilla's RunList stops after
/// `server.foodSpoilingBudgetMs` (0.05 ms) of wall time; the captures' recorded jobs put that at
/// 2–17 items a frame (median ~7). Gotcha: the per-item interval sets the f32 rounding of each
/// deduction (PERSISTENCE.md § Disk form).
pub const JOBS_PER_FRAME: usize = 7;

/// `FoodSpoilingWorkQueue.lastUpdated` (`TimeSince` = `Time.time` then, never pruned), its
/// `workList` and round-robin `currentIndex`, the holder scan's cache and the uids vanilla's
/// records pin.
#[derive(Resource, Debug, Default)]
pub struct SpoilQueue {
    last: FxHashMap<u64, f32>,
    list: Vec<u64>,
    current: usize,
    ix: Index,
    pinned: Option<FxHashSet<u64>>,
    scratch: Scratch,
}

/// The frame's food holders, reused across frames: their uids back to back, and per holder its
/// entity, kind and end in `uids`.
#[derive(Debug, Default)]
struct Scratch {
    uids: Vec<u64>,
    holders: Vec<(Entity, Holder, usize)>,
}

/// Vanilla's recorded jobs: the uids they name (`ClockPins::spoil` keys) and the aliases they run on.
pub struct Recorded<'a> {
    pub spoil: &'a HashMap<String, VecDeque<Tick>>,
    pub alias: &'a HashMap<u64, u64>,
}

/// This frame's job indices: `budget` from `current`, wrapping over `n` items; advances `current`.
pub fn window(current: &mut usize, n: usize, budget: usize) -> Vec<usize> {
    if *current >= n {
        *current = 0;
    }
    let start = *current;
    let take = budget.min(n);
    *current = (start + take) % n.max(1);
    (0..take).map(|i| (start + i) % n).collect()
}

/// `workList` (a ListHashSet: `Add` appends at `OnItemCreated`, `Remove` at `OnRemove` swap-removes)
/// brought to the food the holders hold now: the gone swap-removed in list order, the new appended
/// in uid order (`Net.sv.TakeUID` order is creation order). Never scan or archetype order.
/// TODO(exact): a save's food goes in in uid order, vanilla's in load order (`Item.Load` → OnItemCreated).
fn sync_list(list: &mut Vec<u64>, present: &FxHashSet<u64>) {
    let mut i = 0;
    while i < list.len() {
        if present.contains(&list[i]) {
            i += 1;
        } else {
            list.swap_remove(i);
        }
    }
    let known: FxHashSet<u64> = list.iter().copied().collect();
    let mut new: Vec<u64> = present.iter().copied().filter(|u| !known.contains(u)).collect();
    new.sort_unstable();
    list.extend(new);
}

/// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.RunJob — the seconds since the item's last
/// job, 0 on its first.
#[crate::probe::hit]
fn time_to_apply(last: &mut FxHashMap<u64, f32>, uid: u64, now: f32) -> f32 {
    last.insert(uid, now).map_or(0.0, |t| now - t)
}

/// `f(item, cold)` for the `uids` under `c`, nested ones with [`Cold::nested`].
fn walk(c: &mut ItemContainer, uids: &[u64], cold: Cold, f: &mut dyn FnMut(&mut Item, Cold)) {
    for i in &mut c.items {
        if uids.contains(&i.uid) {
            f(i, cold);
        }
        if let Some(c) = i.contents.as_deref_mut() {
            walk(c, uids, cold.nested(), f);
        }
    }
}

/// One job: the item's deduction; a spoiled item goes on `spoiled` as `(uid, itemid)`.
fn job(i: &mut Item, cold: Cold, q: &mut SpoilQueue, now: f32, spoiled: &mut Vec<(u64, i32)>) -> bool {
    let d = deduct(i, cold, time_to_apply(&mut q.last, i.uid, now), false);
    if d.spoiled {
        spoiled.push((i.uid, i.itemid));
    }
    d.dirty
}

/// The jobs on `uids` in `e`'s containers; values move silently (`setDirty` false), a changed
/// refrigeration flag dirties its container. Returns the spoiled items.
fn run_in<C: Component<Mutability = Mutable>>(world: &mut World, e: Entity, uids: &[u64], q: &mut SpoilQueue, now: f32, cs: fn(&mut C) -> Vec<&mut ItemContainer>) -> Vec<(u64, i32)> {
    let cold = Cold::at(world, e);
    let mut spoiled = Vec::new();
    let Some(mut comp) = world.get_mut::<C>(e) else { return spoiled };
    let mut changed = false;
    for c in cs(comp.bypass_change_detection()) {
        let mut dirty = false;
        walk(c, uids, cold, &mut |i, cold| dirty |= job(i, cold, q, now, &mut spoiled));
        c.dirty |= dirty;
        changed |= dirty;
    }
    if changed {
        comp.set_changed();
    }
    spoiled
}

/// A world item's contents (`uids`) and its own item when it is food (no parent: never cold).
fn run_world(world: &mut World, e: Entity, uids: &[u64], own: bool, q: &mut SpoilQueue, now: f32) -> Vec<(u64, i32)> {
    let cold = Cold::at(world, e).nested();
    let mut spoiled = Vec::new();
    let Some(mut wi) = world.get_mut::<WorldItem>(e) else { return spoiled };
    let it = &mut wi.bypass_change_detection().0;
    let mut changed = own && job(it, Cold::default(), q, now, &mut spoiled);
    if let Some(c) = it.contents.as_deref_mut() {
        walk(c, uids, cold, &mut |i, cold| changed |= job(i, cold, q, now, &mut spoiled));
    }
    if changed {
        crate::entity::invoke_lockstep::send_item_update(world, e);
    }
    spoiled
}

/// port: PersistentObjectWorkQueue.RunList for `foodSpoilItems` (`ServerMgr` BudgetedUpdate),
/// `budget` jobs: the frame's recorded count, else [`JOBS_PER_FRAME`]. A job on an item the
/// records pin holds its place in the round robin but runs in `spoil::spoil`, so the others keep
/// vanilla's per-item interval.
#[crate::probe::hit]
pub fn run(world: &mut World, budget: usize, recorded: Option<Recorded>) {
    let now = world.resource::<SimTime>().seconds();
    // Taken, not removed: a resource is an entity, and respawning it moves later entity ids.
    let mut q = std::mem::take(&mut *world.get_resource_or_init::<SpoilQueue>());
    if let Some(r) = &recorded {
        let pinned = q.pinned.get_or_insert_with(|| r.spoil.keys().filter_map(|k| k.parse().ok()).collect());
        pinned.extend(r.alias.values());
    }
    let pinned = q.pinned.take().unwrap_or_default();
    let mut s = std::mem::take(&mut q.scratch);
    s.uids.clear();
    s.holders.clear();
    each_holder(world, &mut q.ix, &mut |e, h, uids| {
        s.uids.extend_from_slice(uids);
        s.holders.push((e, h, s.uids.len()));
    });
    // Where each food item is (a uid held twice: the last holder scanned); `true`: a world item's own.
    let mut at: FxHashMap<u64, (Entity, Holder, bool)> = FxHashMap::default();
    let mut start = 0;
    for &(e, h, end) in &s.holders {
        for &u in &s.uids[start..end] {
            at.insert(u, (e, h, false));
        }
        start = end;
    }
    q.scratch = s;
    at.extend(food_world_items(world).into_iter().map(|(e, u)| (u, (e, Holder::World, true))));
    let present: FxHashSet<u64> = at.keys().copied().collect();
    sync_list(&mut q.list, &present);
    let due: Vec<u64> = window(&mut q.current, q.list.len(), budget).into_iter().map(|i| q.list[i]).filter(|u| !pinned.contains(u)).collect();
    q.pinned = recorded.is_some().then_some(pinned);
    // RunList's jobs in list order, one item each
    for uid in due {
        let (e, h, own) = at[&uid];
        let (uids, q) = (&[uid][..], &mut q);
        let spoiled = match h {
            Holder::Loot => run_in::<LootInventory>(world, e, uids, q, now, |c| vec![&mut c.0]),
            Holder::Customer => run_in::<CustomerInventory>(world, e, uids, q, now, |c| vec![&mut c.0]),
            Holder::Mailbox => run_in::<MailboxInput>(world, e, uids, q, now, |c| vec![&mut c.0]),
            Holder::Horse => run_in::<HorseInventories>(world, e, uids, q, now, |c| vec![&mut c.0, &mut c.1]),
            Holder::Player => run_in::<PlayerInventory>(world, e, uids, q, now, |c| c.containers.0.iter_mut().collect()),
            Holder::Corpse => run_in::<PlayerCorpse>(world, e, uids, q, now, |c| c.containers.iter_mut().collect()),
            Holder::World if own => run_world(world, e, &[], true, q, now),
            Holder::World => run_world(world, e, uids, false, q, now),
        };
        for (uid, itemid) in spoiled {
            swap(world, e, h, uid, itemid);
        }
    }
    *world.resource_mut::<SpoilQueue>() = q;
}
