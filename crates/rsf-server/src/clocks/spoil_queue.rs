//! `ItemModFoodSpoiling.foodSpoilItems` run by ours where no capture pins its jobs (live play,
//! lockstep world checks, captures without ClockTap's spoil records): round-robin, a few food
//! items a frame as vanilla's budget (docs/server/PERSISTENCE.md § Disk form).

use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use rustc_hash::FxHashMap;

use super::refrigeration::{Cold, deduct};
use super::spoil::{Holder, Index, each_holder, food_world_items};
use super::spoil_swap::swap;
use crate::base::mailbox::MailboxInput;
use crate::combat::corpse::PlayerCorpse;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::world_item::WorldItem;
use crate::item::{Item, ItemContainer};
use crate::loot::{CustomerInventory, LootInventory};
use crate::sim::SimTime;
use crate::vehicle::horse_inventory::HorseInventories;

/// Jobs per frame. Vanilla's RunList stops after `server.foodSpoilingBudgetMs` (0.05 ms) of
/// wall time; the captures' recorded jobs put that at 2–17 items a frame (median ~7). Gotcha:
/// one job per item per frame at 240 fps loses each deduction to f32 rounding above 2^17 s.
const JOBS_PER_FRAME: usize = 7;

/// `FoodSpoilingWorkQueue.lastUpdated` (`TimeSince` = `Time.time` then, never pruned), the
/// round-robin `currentIndex` and the holder scan's cache.
#[derive(Resource, Debug, Default)]
pub struct SpoilQueue {
    last: FxHashMap<u64, f32>,
    current: usize,
    ix: Index,
}

/// This frame's job indices: `JOBS_PER_FRAME` from `current`, wrapping over `n` items; advances
/// `current`.
fn window(current: &mut usize, n: usize) -> Vec<usize> {
    if *current >= n {
        *current = 0;
    }
    let start = *current;
    let take = JOBS_PER_FRAME.min(n);
    *current = (start + take) % n.max(1);
    (0..take).map(|i| (start + i) % n).collect()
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
    let d = deduct(i, cold, time_to_apply(&mut q.last, i.uid, now));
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
        schedule(world, e, Invoke::SendItemUpdate, 0.1);
    }
    spoiled
}

/// port: PersistentObjectWorkQueue.RunList for `foodSpoilItems` (`ServerMgr` BudgetedUpdate),
/// the budget as [`JOBS_PER_FRAME`].
#[crate::probe::hit]
pub fn run(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    // Taken, not removed: a resource is an entity, and respawning it moves later entity ids.
    let mut q = std::mem::take(&mut *world.get_resource_or_init::<SpoilQueue>());
    let mut hs: Vec<(Entity, Holder, Vec<u64>)> = Vec::new();
    each_holder(world, &mut q.ix, &mut |e, h, uids| {
        if !uids.is_empty() {
            hs.push((e, h, uids.to_vec()));
        }
    });
    let own = food_world_items(world);
    let all: Vec<(Entity, u64)> = hs.iter().flat_map(|(e, _, uids)| uids.iter().map(|&u| (*e, u))).chain(own.iter().copied()).collect();
    let due: Vec<(Entity, u64)> = window(&mut q.current, all.len()).into_iter().map(|i| all[i]).collect();
    let own: Vec<(Entity, u64)> = own.into_iter().filter(|o| due.contains(o)).collect();
    for (e, _, uids) in &mut hs {
        uids.retain(|u| due.contains(&(*e, *u)));
    }
    hs.retain(|(e, _, uids)| !uids.is_empty() || own.iter().any(|&(o, _)| o == *e));
    for (e, h, uids) in &hs {
        let (e, uids, q) = (*e, &uids[..], &mut q);
        let spoiled = match h {
            Holder::Loot => run_in::<LootInventory>(world, e, uids, q, now, |c| vec![&mut c.0]),
            Holder::Customer => run_in::<CustomerInventory>(world, e, uids, q, now, |c| vec![&mut c.0]),
            Holder::Mailbox => run_in::<MailboxInput>(world, e, uids, q, now, |c| vec![&mut c.0]),
            Holder::Horse => run_in::<HorseInventories>(world, e, uids, q, now, |c| vec![&mut c.0, &mut c.1]),
            Holder::Player => run_in::<PlayerInventory>(world, e, uids, q, now, |c| c.containers.0.iter_mut().collect()),
            Holder::Corpse => run_in::<PlayerCorpse>(world, e, uids, q, now, |c| c.containers.iter_mut().collect()),
            Holder::World => run_world(world, e, uids, own.iter().any(|&(o, _)| o == e), q, now),
        };
        for (uid, itemid) in spoiled {
            swap(world, e, *h, uid, itemid);
        }
    }
    for &(e, _) in own.iter().filter(|(e, _)| !hs.iter().any(|(h, _, _)| h == e)) {
        for (uid, itemid) in run_world(world, e, &[], true, &mut q, now) {
            swap(world, e, Holder::World, uid, itemid);
        }
    }
    *world.resource_mut::<SpoilQueue>() = q;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::truth::ItemDefinition;

    fn left(world: &World, e: Entity) -> f32 {
        world.get::<WorldItem>(e).unwrap().0.instance_data.as_ref().unwrap().data_float
    }

    #[test]
    fn every_food_item_spoils_each_frame_from_its_first_job() {
        let mut world = World::new();
        let def = ItemDefinition { spoil_hours: Some(48.0), ..Default::default() };
        let a = world.spawn(WorldItem(Item::new(1, &def, 1, 0))).id();
        let step =|w: &mut World, t: f32| {
            w.insert_resource(SimTime { now: std::time::Duration::from_secs_f32(t), ..Default::default() });
            run(w);
        };
        step(&mut world, 10.0);
        assert_eq!(left(&world, a), 172800.0);
        step(&mut world, 10.03125);
        step(&mut world, 10.0625);
        assert_eq!(left(&world, a), 172800.0 - 0.0625);
    }

    #[test]
    fn the_window_runs_round_robin_and_wraps() {
        let mut current = 0;
        assert_eq!(window(&mut current, 15), (0..7).collect::<Vec<_>>());
        assert_eq!(window(&mut current, 15), (7..14).collect::<Vec<_>>());
        assert_eq!(window(&mut current, 15), [14, 0, 1, 2, 3, 4, 5]);
        assert_eq!(window(&mut current, 3), [0, 1, 2], "a shrunk list restarts");
        assert!(window(&mut current, 0).is_empty());
    }
}
