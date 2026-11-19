//! Oxide hooks on a player's input, voice, locks, item commands, loot and crafting
//! (docs/server/PLUGINS-HOOKS.md). Each starts with its `subscribed` bit. Slots
//! (dotnet/RsfHost/PlayerHooks.cs): a craft task is `ints` = (blueprint item id, task uid,
//! amount) with its skin in `value2`; an item is `value` = uid (+ `item` when it is not the
//! player's yet).

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::hooks::{call, call_out, take_container_sets};
use crate::item::ItemContainer;
use crate::loot::LootInventory;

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

/// OnPlayerTick(player, PlayerTick, wasPlayerStalled) — BasePlayer.OnReceiveTick after the input
/// flip: non-null skips the tick. The tick is re-encoded only when subscribed.
pub fn player_tick(world: &mut World, player: Entity, tick: &impl rsf_proto::Message, stalled: bool) -> bool {
    if !subscribed(Hook::OnPlayerTick) {
        return false;
    }
    let bytes = tick.to_bytes().unwrap_or_default();
    call(world, Hook::OnPlayerTick, player, None, Args { bytes: &bytes, flag: i32::from(stalled), ..Args::default() })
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

/// OnLootSpawn(container) — LootContainer.SpawnLoot before the refill: non-null skips it. The
/// plugin's own fill of `inventory` lands before the refill goes on, as in vanilla.
pub fn loot_spawn(world: &mut World, container: Entity) -> bool {
    if !subscribed(Hook::OnLootSpawn) {
        return false;
    }
    let Some(LootInventory(mut c)) = world.get::<LootInventory>(container).cloned() else { return false };
    let skip = loot_spawn_init(world, container, &mut c);
    world.entity_mut(container).insert(LootInventory(c));
    skip
}

/// OnLootSpawn(lootFill) — LootFill.DelayFill once its StorageContainer exists: non-null skips the
/// fill. `flag` 1 = the entity's LootFill component; `storage` = its `StorageContainer`.
pub fn loot_fill(world: &mut World, e: Entity, storage: Entity) -> bool {
    subscribed(Hook::OnLootSpawn) && call(world, Hook::OnLootSpawn, e, Some(storage), Args { flag: 1, ..Args::default() })
}

/// OnLootSpawn at ServerInit's fill, before `c` is the entity's: it is there for the call, so the
/// plugin's `inventory` reads it; its edits apply to `c` at once.
pub fn loot_spawn_init(world: &mut World, container: Entity, c: &mut ItemContainer) -> bool {
    if !subscribed(Hook::OnLootSpawn) {
        return false;
    }
    world.entity_mut(container).insert(LootInventory(c.clone()));
    let skip = call(world, Hook::OnLootSpawn, container, None, Args::default());
    world.entity_mut(container).remove::<LootInventory>();
    let net_id = world.get::<crate::entity::Networkable>(container).map_or(0, |n| n.id.0);
    for set in take_container_sets(world, net_id) {
        super::writes::apply_set(world, c, &set);
    }
    skip
}

/// CanCraft(crafter, blueprint, amount, free) — start of ItemCrafter.CanCraft: a `bool` is the answer.
pub fn can_craft(world: &mut World, player: Entity, itemid: i32, amount: i32, free: bool) -> Option<bool> {
    if !subscribed(Hook::CanCraft) {
        return None;
    }
    let args = Args { ints: [itemid, amount, 0], flag: i32::from(free), ..Args::default() };
    call_out(world, Hook::CanCraft, player, None, args).1
}

/// CanCraft(blueprints, itemDefinition, skinItemId) — PlayerBlueprints.CanCraft past the definition
/// check (flag 2 picks this overload on the host): a `bool` is the answer.
pub fn blueprints_can_craft(world: &mut World, player: Entity, itemid: i32, skin: i32) -> Option<bool> {
    if !subscribed(Hook::CanCraft) {
        return None;
    }
    let args = Args { ints: [itemid, skin, 0], flag: 2, ..Args::default() };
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

/// OnItemCraftCancelled(task, crafter) — ItemCrafter.CancelTask, the task marked cancelled.
pub fn item_craft_cancelled(world: &mut World, player: Entity, t: &Task) {
    if subscribed(Hook::OnItemCraftCancelled) {
        call(world, Hook::OnItemCraftCancelled, player, None, task_args(t));
    }
}

/// OnItemCraftFinished(task, item, crafter) — ItemCrafter.FinishCrafting before the give; the
/// item (amount, skin) changed in place.
pub fn item_craft_finished(world: &mut World, player: Entity, t: &Task, uid: u64, item: &mut HookItem) {
    if subscribed(Hook::OnItemCraftFinished) {
        call(world, Hook::OnItemCraftFinished, player, None, Args { value: uid, item: Some(item), ..task_args(t) });
    }
}

/// OnLootNetworkUpdate(loot) — PlayerLoot.SendUpdate, the player valid; `source` = what it loots
/// (`entitySource`); non-null: nothing sent.
pub fn loot_network_update(world: &mut World, player: Entity, source: Option<Entity>) -> bool {
    subscribed(Hook::OnLootNetworkUpdate) && call(world, Hook::OnLootNetworkUpdate, player, source, Args::default())
}

/// OnInventoryNetworkUpdate(inventory, container, updateItemContainer, type, mode) —
/// PlayerInventory.SendUpdatedInventoryInternal before the send: `update` = the
/// UpdateItemContainer, replaced by the plugin's edit; non-null: nothing sent.
pub fn inventory_network_update(world: &mut World, player: Entity, ty: usize, mode: i32, update: &mut Vec<u8>) -> bool {
    if !subscribed(Hook::OnInventoryNetworkUpdate) {
        return false;
    }
    let args = Args { ints: [ty as i32, mode, 0], buffer: Some(update), ..Args::default() };
    call(world, Hook::OnInventoryNetworkUpdate, player, None, args)
}

/// OnPlayerColliderEnable(player, collider) — BasePlayer.EnablePlayerCollider before its enabled
/// guard (ServerInit, RespawnAt, Start/EndSleeping); non-null: an off collider stays off.
pub fn player_collider_enable(world: &mut World, player: Entity) -> bool {
    subscribed(Hook::OnPlayerColliderEnable) && call(world, Hook::OnPlayerColliderEnable, player, None, Args::default())
}

/// [`player_collider_enable`] then our colliders, unless refused.
pub fn enable_player_collider(world: &mut World, player: Entity) {
    if !player_collider_enable(world, player) {
        crate::entity::colliders::add_colliders(world, player);
    }
}
