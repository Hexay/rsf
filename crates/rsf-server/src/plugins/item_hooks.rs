//! Oxide's item hooks: OnItemUse, CanAcceptItem, CanWearItem, CanStackItem, OnLoseCondition, OnItemAddedToContainer,
//! OnItemRemovedFromContainer (docs/server/PLUGINS-HOOKS.md). Slots (dotnet/RsfHost/ItemHooks.cs): `value` = item uid,
//! `value2` = container uid, `item` = the item as the server has it.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::{call, call_full, call_out};
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::item::gate::Gate;
use crate::loot::LootInventory;

fn hook_item(i: &Item) -> HookItem {
    HookItem { item_id: i.itemid, amount: i.amount, skin: i.skin }
}

/// OnItemUse(item, amount) — Item.UseItem once `amount > 0`, on `player`'s item `uid`: an `int`
/// result replaces the amount (Oxide's UseArgumentAndReturn).
pub fn item_use(world: &mut World, player: Entity, uid: u64, n: i32) -> i32 {
    if n <= 0 || !subscribed(Hook::OnItemUse) {
        return n;
    }
    let Some(inv) = world.get::<PlayerInventory>(player) else { return n };
    let Some((c, i)) = inv.containers.find(uid) else { return n };
    let item = hook_item(&inv.containers.0[c].items[i]);
    fire_item_use(world, player, uid, item, n)
}

/// OnItemUse on item `uid` of storage entity `e`'s container (turret ammo, fuel tanks, quarry
/// fuel, coop eggs).
pub fn item_use_in(world: &mut World, e: Entity, uid: u64, n: i32) -> i32 {
    if n <= 0 || !subscribed(Hook::OnItemUse) {
        return n;
    }
    let Some(item) = world.get::<LootInventory>(e).and_then(|c| c.0.find(uid).map(|i| hook_item(&c.0.items[i]))) else { return n };
    fire_item_use(world, e, uid, item, n)
}

/// OnItemUse on an item no container holds (a craft's taken ingredients); `by` = the crafter.
pub fn item_use_loose(world: &mut World, by: Entity, item: &Item, n: i32) -> i32 {
    if n <= 0 || !subscribed(Hook::OnItemUse) {
        return n;
    }
    fire_item_use(world, by, item.uid, hook_item(item), n)
}

fn fire_item_use(world: &mut World, e: Entity, uid: u64, mut item: HookItem, n: i32) -> i32 {
    let args = Args { value: uid, ints: [n, 0, 0], item: Some(&mut item), ..Args::default() };
    match call_full(world, Hook::OnItemUse, e, None, args) {
        Some(out) if out.ints[1] == 1 => out.ints[0],
        _ => n,
    }
}

/// The CanAcceptItem answers for one move by `player`. `dry` runs the move on a copy with the
/// gate until it asks nothing new; each new question fires the hook on the world as it was
/// before the move (vanilla asks mid-move, where an earlier step of the same move is already done).
pub fn settle_accept(world: &mut World, player: Option<Entity>, mut dry: impl FnMut(&World, &mut Gate)) -> Gate {
    let hooks = [Hook::CanAcceptItem, Hook::CanWearItem, Hook::CanEquipItem, Hook::CanStackItem, Hook::OnMaxStackable];
    if !hooks.into_iter().any(subscribed) {
        return Gate::open();
    }
    let mut gate = Gate::listening();
    // Each round answers at least one new question; a move asks only a few. CanWearItem's and
    // CanStackItem's are answered first: an accept question asked past an unanswered one of
    // theirs may not be asked.
    for _ in 0..16 {
        gate.take_max_seen();
        gate.take_stack_seen();
        crate::item::container_log::dry(|| dry(world, &mut gate));
        let wear = gate.take_wear_asked();
        let stack = gate.take_stack_asked();
        let max = gate.take_max_asked();
        let asked = gate.take_asked();
        if !wear.is_empty() || !stack.is_empty() || !max.is_empty() {
            for (ask, item) in max {
                let n = super::stack_hooks::max_stackable_ask(world, player, ask, &item);
                gate.answer_max(ask, n);
            }
            for (ask, item) in wear {
                let ok = can_wear_item(world, ask.0, &item, ask.3);
                gate.answer_wear(ask, ok);
            }
            for (ask, a, b) in stack {
                let ok = can_stack_item(world, player, &a, &b);
                gate.answer_stack(ask, ok);
            }
            continue;
        }
        if asked.is_empty() {
            super::stack_hooks::repeat_max(world, &mut gate, |w, ask, item| _ = super::stack_hooks::max_stackable_ask(w, player, ask, item));
            // CanStackItem per call too (see `stack_hooks::repeat_max`)
            for (_, a, b, n) in gate.take_stack_seen() {
                for _ in 1..n {
                    can_stack_item(world, player, &a, &b);
                }
            }
            break;
        }
        for ((container, uid, amount, target), item) in asked {
            let ok = can_accept_item(world, container, &item, target, player);
            gate.answer((container, uid, amount, target), ok);
        }
    }
    gate
}

/// [`can_accept_item`] into entity `e`'s loot inventory (one question: the single-container
/// deposit paths, which settle no dry run).
pub fn accepts_into(world: &mut World, e: Entity, item: &Item, target: i32, player: Option<Entity>) -> bool {
    if !subscribed(Hook::CanAcceptItem) {
        return true;
    }
    let Some(uid) = world.get::<LootInventory>(e).map(|l| l.0.uid) else { return true };
    can_accept_item(world, uid, item, target, player)
}

/// CanAcceptItem(container, item, targetPos, player) where ItemContainer.CanAcceptItem has passed
/// `onlyAllowedItems`: a CanAcceptResult other than CanAccept refuses. Out: `ints` = [result, _,
/// 1 = answered].
pub fn can_accept_item(world: &mut World, container: u64, item: &Item, target: i32, player: Option<Entity>) -> bool {
    if !subscribed(Hook::CanAcceptItem) {
        return true;
    }
    let Some((owner, which)) = container_owner(world, container) else { return true };
    let mut hi = hook_item(item);
    let args = Args { value: item.uid, value2: container, ints: [which, target, 0], item: Some(&mut hi), ..Args::default() };
    match call_full(world, Hook::CanAcceptItem, owner, player, args) {
        Some(out) if out.ints[2] == 1 => out.ints[0] == 0,
        _ => true,
    }
}

/// CanWearItem / CanEquipItem(inventory, item, targetSlot, player) — start of
/// PlayerInventory.CanWearItem / CanEquipItem, the wear / belt container's `canAcceptItem`: a
/// `bool` replaces vanilla's check (the flag slot).
fn can_wear_item(world: &mut World, container: u64, item: &Item, target: i32) -> Option<bool> {
    let (owner, which) = container_owner(world, container)?;
    let hook = if which == crate::item::moves::BELT as i32 { Hook::CanEquipItem } else { Hook::CanWearItem };
    if !subscribed(hook) {
        return None;
    }
    let mut hi = hook_item(item);
    let args = Args { value: item.uid, value2: container, ints: [which, target, 0], item: Some(&mut hi), ..Args::default() };
    call_out(world, hook, owner, None, args).1
}

/// CanStackItem(item, targetItem) — start of Item.CanStack, `a` the stack, `b` the moving item,
/// both `player`'s or loose (`items`); a `bool` replaces vanilla's answer.
fn can_stack_item(world: &mut World, player: Option<Entity>, a: &Item, b: &Item) -> Option<bool> {
    let player = player.filter(|_| subscribed(Hook::CanStackItem))?;
    let mut items = [hook_item(a), hook_item(b)];
    let args = Args { value: a.uid, value2: b.uid, items: &mut items, ..Args::default() };
    call_out(world, Hook::CanStackItem, player, None, args).1
}

/// OnLoseCondition(item, ref amount) — Oxide's IOnLoseCondition in Item.LoseCondition once the
/// item has a condition, on item `uid` of `owner` (a player or a loot inventory): the amount the
/// plugins leave (`position[0]`).
pub fn lose_condition(world: &mut World, owner: Entity, uid: u64, amount: f32) -> f32 {
    if !subscribed(Hook::OnLoseCondition) {
        return amount;
    }
    let held = world
        .get::<PlayerInventory>(owner)
        .and_then(|inv| inv.containers.find(uid).map(|(c, i)| (hook_item(&inv.containers.0[c].items[i]), inv.containers.0[c].items[i].condition)))
        .or_else(|| world.get::<LootInventory>(owner).and_then(|l| l.0.find(uid).map(|i| (hook_item(&l.0.items[i]), l.0.items[i].condition))));
    let Some((mut item, Some(_))) = held else { return amount };
    let args = Args { value: uid, position: [amount, 0.0, 0.0], item: Some(&mut item), ..Args::default() };
    call_full(world, Hook::OnLoseCondition, owner, None, args).map_or(amount, |out| out.position[0])
}

/// OnItemAddedToContainer / OnItemRemovedFromContainer(container, item) at the end of a
/// successful ItemContainer.Insert / Remove, fired in order after the handler
/// (`item::container_log`). The container's owner is a player or a loot inventory; moves in
/// other containers, or ones gone by then, fire nothing.
pub(super) fn fire_container_moves(world: &mut World) {
    for m in crate::item::container_log::take() {
        let found = container_owner(world, m.container);
        if tracing::enabled!(target: "rsf_server::plugins::moves", tracing::Level::DEBUG) {
            let owner = found.map(|(e, _)| crate::guns::verify::short_name(world, e)).unwrap_or_default();
            tracing::debug!(target: "rsf_server::plugins::moves", added = m.added, owner, which = found.map_or(-9, |f| f.1));
        }
        let Some((owner, which)) = found else { continue };
        let hook = if m.added { Hook::OnItemAddedToContainer } else { Hook::OnItemRemovedFromContainer };
        let mut item = hook_item(&m.item);
        let args = Args { value: m.item.uid, value2: m.container, ints: [which, 0, 0], item: Some(&mut item), ..Args::default() };
        call(world, hook, owner, None, args);
    }
}

/// OnItemAddedToContainer for each item `e` holds at plugin boot: SaveRestore.Load's
/// `Spawn(); Load(info)` inserts them after the entity's OnEntitySpawned (`hooks::spawned_before_boot`).
pub(super) fn loaded_items(world: &mut World, e: Entity) {
    if !subscribed(Hook::OnItemAddedToContainer) {
        return;
    }
    let mut moves: Vec<(u64, i32, Item)> = Vec::new();
    if let Some(inv) = world.get::<PlayerInventory>(e) {
        for (k, c) in inv.containers.0.iter().enumerate() {
            moves.extend(c.items.iter().map(|i| (c.uid, k as i32, i.clone())));
        }
    }
    if let Some(LootInventory(c)) = world.get::<LootInventory>(e) {
        moves.extend(c.items.iter().map(|i| (c.uid, -1, i.clone())));
    }
    for (container, which, it) in moves {
        let mut item = hook_item(&it);
        let args = Args { value: it.uid, value2: container, ints: [which, 0, 0], item: Some(&mut item), ..Args::default() };
        call(world, Hook::OnItemAddedToContainer, e, None, args);
    }
}

/// OnMeleeThrown(player, item) — end of BaseMelee.CLProject, the item released; `amount` = what
/// is left of it.
pub fn melee_thrown(world: &mut World, player: Entity, item: &Item, amount: i32) {
    if subscribed(Hook::OnMeleeThrown) {
        let mut thrown = HookItem { amount, ..hook_item(item) };
        call(world, Hook::OnMeleeThrown, player, None, Args { item: Some(&mut thrown), value: item.uid, ..Args::default() });
    }
}

/// The owner and which of its containers: a player's main/belt/wear or a corpse's main/wear/belt
/// index, -1 = a loot inventory.
pub(super) fn container_owner(world: &mut World, uid: u64) -> Option<(Entity, i32)> {
    let mut players = world.query::<(Entity, &PlayerInventory)>();
    let player = players
        .iter(world)
        .find_map(|(e, inv)| inv.containers.0.iter().position(|c| c.uid == uid).map(|i| (e, i as i32)));
    if player.is_some() {
        return player;
    }
    let mut corpses = world.query::<(Entity, &crate::combat::corpse::PlayerCorpse)>();
    let corpse = corpses.iter(world).find_map(|(e, c)| c.containers.iter().position(|c| c.uid == uid).map(|i| (e, i as i32)));
    if corpse.is_some() {
        return corpse;
    }
    let mut loot = world.query::<(Entity, &LootInventory)>();
    loot.iter(world).find(|(_, l)| l.0.uid == uid).map(|(e, _)| (e, -1))
}
