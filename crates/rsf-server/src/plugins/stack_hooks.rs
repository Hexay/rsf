//! OnItemSplit and OnMaxStackable (docs/server/PLUGINS-HOOKS.md). Slots
//! (dotnet/RsfHost/ItemHooks.cs): `value` = item uid, `items` = the items passed and returned.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::call_full;
use crate::item::Item;
use crate::item::gate::Gate;
use crate::item::give::SplitAnswer;
use crate::item::moves::Containers;
use crate::item::take::{Split, split_point};
use crate::truth::ItemDefinitions;

/// The survey charge as [`survey_gather`] passes it, taken before `Explode` kills it.
pub fn survey_charge(world: &World, charge: Entity) -> Option<rsf_plugins::EntityInfo> {
    subscribed(Hook::OnSurveyGather).then(|| super::view::info(world, charge)).flatten()
}

/// OnSurveyGather(surveyCharge, item) — SurveyCharge.Explode per created item, before its drop;
/// the item changed in place (the host's Gather path).
pub fn survey_gather(world: &mut World, charge: Option<&rsf_plugins::EntityInfo>, item: &mut Item) {
    let Some(charge) = charge.filter(|_| subscribed(Hook::OnSurveyGather)) else { return };
    let mut hi = HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
    super::hooks::call_as(world, Hook::OnSurveyGather, *charge, None, Args { item: Some(&mut hi), ..Args::default() });
    (item.amount, item.skin) = (hi.amount, hi.skin);
}

/// OnMaxStackable(item) — end of Item.MaxStackable, `native` computed, for an item in container
/// `container` (a player's or a loot inventory's: `ints[0]` = which, `ints[1]` = native). An
/// `int` replaces it (out `ints` = [it, _, 1]).
pub fn max_stackable(world: &mut World, container: u64, item: &Item, native: i32) -> Option<i32> {
    if !subscribed(Hook::OnMaxStackable) {
        return None;
    }
    let (owner, which) = super::item_hooks::container_owner(world, container)?;
    max_stackable_of(world, owner, which, container, item, native)
}

/// [`max_stackable`] for a gate's question: a loose item's (container 0) goes to `holder`.
pub fn max_stackable_ask(world: &mut World, holder: Option<Entity>, ask: crate::item::gate::Ask, item: &Item) -> Option<i32> {
    match (ask.0, holder) {
        (0, Some(h)) if subscribed(Hook::OnMaxStackable) => max_stackable_of(world, h, -1, 0, item, ask.3),
        (0, _) => None,
        _ => max_stackable(world, ask.0, item, ask.3),
    }
}

/// OnMaxStackable for an item no container holds, `holder` = the entity it is passed as.
pub fn max_stackable_loose(world: &mut World, holder: Entity, item: &Item) -> Option<i32> {
    subscribed(Hook::OnMaxStackable).then(|| max_stackable_of(world, holder, -1, 0, item, item.stackable)).flatten()
}

/// DroppedItem.OnCollision's `item.MaxStackable()` at a collision enter of world item `e`: the
/// hook only (the merge itself is `item_physics::merge::on_contacts`, per step).
pub fn world_item_collided(world: &mut World, e: Entity) {
    if !subscribed(Hook::OnMaxStackable) {
        return;
    }
    if let Some(item) = world.get::<crate::entity::world_item::WorldItem>(e).map(|w| w.0.clone()) {
        tracing::debug!("OnMaxStackable at a collision enter: item {}", item.itemid);
        max_stackable_loose(world, e, &item);
    }
}

fn max_stackable_of(world: &mut World, owner: Entity, which: i32, container: u64, item: &Item, native: i32) -> Option<i32> {
    let mut hi = HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
    let args = Args { value: item.uid, value2: container, ints: [which, native, 0], item: Some(&mut hi), ..Args::default() };
    call_full(world, Hook::OnMaxStackable, owner, None, args).filter(|o| o.ints[2] == 1).map(|o| o.ints[0])
}

/// The OnMaxStackable answers for one placement into `owner`'s loot container, which may be out
/// of the world: `dry` runs it on a copy with the gate until it asks nothing new.
pub fn settle_max(world: &mut World, owner: Entity, mut dry: impl FnMut(&World, &mut Gate)) -> Gate {
    if !subscribed(Hook::OnMaxStackable) {
        return Gate::open();
    }
    let mut gate = Gate::listening();
    // Each round answers at least one new question; a placement asks only a few.
    for _ in 0..16 {
        gate.take_max_seen();
        dry(world, &mut gate);
        let asked = gate.take_max_asked();
        if asked.is_empty() {
            repeat_max(world, &mut gate, |w, ask, item| _ = max_stackable_of(w, owner, -1, ask.0, item, ask.3));
            break;
        }
        for (ask, item) in asked {
            let n = max_stackable_of(world, owner, -1, ask.0, &item, ask.3);
            gate.answer_max(ask, n);
        }
    }
    gate
}

/// Vanilla fires OnMaxStackable on every Item.MaxStackable call; a gate settles each distinct
/// question once. `fire` repeats the settled dry run's further calls (answers already in hand).
pub fn repeat_max(world: &mut World, gate: &mut Gate, mut fire: impl FnMut(&mut World, crate::item::gate::Ask, &Item)) {
    for (ask, item, n) in gate.take_max_seen() {
        for _ in 1..n {
            fire(world, ask, &item);
        }
    }
}

/// OnItemSplit(item, split_Amount) — Item.SplitItem past its amount checks, on `holder`'s item (a
/// player or a loot inventory). A returned `Item` replaces the split (ExitWhenValidType): out
/// `items` = [the source after the call, it], `ints[1]` = 1, `ints[2]` = 1 with its condition in
/// `position`.
pub fn item_split(world: &mut World, holder: Entity, src: &Item, n: i32) -> Option<SplitAnswer> {
    if !subscribed(Hook::OnItemSplit) || n <= 0 || n >= src.amount {
        return None;
    }
    let mut items = [HookItem { item_id: src.itemid, amount: src.amount, skin: src.skin }, HookItem::default()];
    let args = Args { value: src.uid, ints: [n, 0, 0], items: &mut items, ..Args::default() };
    let out = call_full(world, Hook::OnItemSplit, holder, None, args).filter(|o| o.handled && o.ints[1] == 1)?;
    let [after, part] = items;
    Some(SplitAnswer {
        source_amount: after.amount,
        itemid: part.item_id,
        amount: part.amount,
        skin: part.skin,
        condition: (out.ints[2] == 1).then_some((out.position[0], out.position[1])),
    })
}

/// [`item_split`] for the split an `ItemContainer.Take` on `holder`'s containers (`containers`,
/// read only when subscribed) would make, found by a dry run of `run`; keyed by the source's uid
/// for [`crate::item::take::splitter`].
pub fn take_split(
    world: &mut World,
    holder: Entity,
    containers: impl FnOnce(&World) -> Option<Containers>,
    run: impl FnOnce(&mut Containers, &ItemDefinitions, &mut Split),
) -> Option<(u64, SplitAnswer)> {
    if !subscribed(Hook::OnItemSplit) {
        return None;
    }
    let cs = containers(world)?;
    let defs = world.resource::<ItemDefinitions>();
    let (src, n) = split_point(&cs, |c, split| run(c, defs, split))?;
    item_split(world, holder, &src, n).map(|a| (src.uid, a))
}
