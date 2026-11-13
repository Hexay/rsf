//! Oxide hooks on a player's input, voice, locks, item commands, loot and crafting
//! (docs/server/PLUGINS-HOOKS.md). Each starts with its `subscribed` bit. Slots
//! (dotnet/RsfHost/PlayerHooks.cs): a craft task is `ints` = (blueprint item id, task uid,
//! amount) with its skin in `value2`; an item is `value` = uid (+ `item` when it is not the
//! player's yet).

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::{call, call_out};

/// A craft task as the hooks see it.
pub struct Task {
    pub itemid: i32,
    pub uid: i32,
    pub amount: i32,
    pub skin: i32,
}

fn task_args(t: &Task) -> Args<'static> {
    Args { ints: [t.itemid, t.uid, t.amount], value2: t.skin as u64, ..Args::default() }
}

/// OnPlayerLootEnd(PlayerLoot) — PlayerLoot.Clear while looting, before the panel closes.
pub fn loot_end(world: &mut World, player: Entity) {
    if subscribed(Hook::OnPlayerLootEnd) {
        call(world, Hook::OnPlayerLootEnd, player, None, Args::default());
    }
}

/// OnPlayerInput(player, serverInput) — BasePlayer.OnReceiveTick after the input flip:
/// non-null ends the tick there.
pub fn player_input(world: &mut World, player: Entity, buttons: (i32, i32), aim: [f32; 3]) -> bool {
    subscribed(Hook::OnPlayerInput)
        && call(world, Hook::OnPlayerInput, player, None, Args { ints: [buttons.0, buttons.1, 0], position: aim, ..Args::default() })
}

/// OnPlayerVoice(player, data) — ServerMgr.OnPlayerVoice: non-null drops it.
pub fn player_voice(world: &mut World, player: Entity, data: &[u8]) -> bool {
    subscribed(Hook::OnPlayerVoice) && call(world, Hook::OnPlayerVoice, player, None, Args { bytes: data, ..Args::default() })
}

/// CanUseLockedEntity(player, lock) — start of CodeLock/KeyLock.OnTryToOpen/OnTryToClose: a
/// plugin's `bool` is the answer.
pub fn can_use_locked(world: &mut World, lock: Entity, player: Entity) -> Option<bool> {
    if !subscribed(Hook::CanUseLockedEntity) {
        return None;
    }
    call_out(world, Hook::CanUseLockedEntity, lock, Some(player), Args::default()).1
}

/// OnItemAction(item, action, player) — PlayerInventory.ItemCmd, the item found and not locked:
/// non-null skips the command.
pub fn item_action(world: &mut World, player: Entity, uid: u64, action: &str) -> bool {
    subscribed(Hook::OnItemAction) && call(world, Hook::OnItemAction, player, None, Args { value: uid, text: action, ..Args::default() })
}

/// OnLootSpawn(container) — LootContainer.SpawnLoot before the refill: non-null skips it.
pub fn loot_spawn(world: &mut World, container: Entity) -> bool {
    subscribed(Hook::OnLootSpawn) && call(world, Hook::OnLootSpawn, container, None, Args::default())
}

/// CanCraft(crafter, blueprint, amount, free) — start of ItemCrafter.CanCraft: a `bool` is the answer.
pub fn can_craft(world: &mut World, player: Entity, itemid: i32, amount: i32, free: bool) -> Option<bool> {
    if !subscribed(Hook::CanCraft) {
        return None;
    }
    let args = Args { ints: [itemid, amount, 0], flag: i32::from(free), ..Args::default() };
    call_out(world, Hook::CanCraft, player, None, args).1
}

/// OnItemCraft(task, owner, null) — ItemCrafter.CraftItem, the task made: a `bool` is CraftItem's
/// answer (nothing queued).
pub fn item_craft(world: &mut World, player: Entity, t: &Task) -> Option<bool> {
    if !subscribed(Hook::OnItemCraft) {
        return None;
    }
    call_out(world, Hook::OnItemCraft, player, None, task_args(t)).1
}

/// OnItemCraftFinished(task, item, crafter) — ItemCrafter.FinishCrafting before the give; the
/// item (amount, skin) changed in place.
pub fn item_craft_finished(world: &mut World, player: Entity, t: &Task, uid: u64, item: &mut HookItem) {
    if subscribed(Hook::OnItemCraftFinished) {
        call(world, Hook::OnItemCraftFinished, player, None, Args { value: uid, item: Some(item), ..task_args(t) });
    }
}
