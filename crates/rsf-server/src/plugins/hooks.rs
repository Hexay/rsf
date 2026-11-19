//! Oxide's entity hooks at our ports of their vanilla call points (docs/server/PLUGINS.md § Entity
//! hooks). Each returns at its `subscribed` bit when no plugin listens (plugins off: never set);
//! a plugin's effects are queued for the next `plugins::frame`, never applied inside a spawn,
//! kill or hit.

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_plugins::{Args, Hit, Hook, HookItem, subscribed};

use super::{Plugins, view, with_host};
use crate::combat::hit::HitInfo;

/// `hook` on `e` (and `other`: the attacker, looter or builder); true = a plugin returned
/// non-null.
pub(super) fn call(world: &mut World, hook: Hook, e: Entity, other: Option<Entity>, args: Args) -> bool {
    call_out(world, hook, e, other, args).0
}

/// As `call`, plus the plugin's `bool` result if it returned one.
pub(super) fn call_out(world: &mut World, hook: Hook, e: Entity, other: Option<Entity>, args: Args) -> (bool, Option<bool>) {
    call_full(world, hook, e, other, args).map_or((false, None), |out| (out.handled, out.value))
}

/// As `call`, with the slots the hook answered in; the effects are queued (`fx` comes back empty).
pub(super) fn call_full(world: &mut World, hook: Hook, e: Entity, other: Option<Entity>, args: Args) -> Option<rsf_plugins::HookOut> {
    let ent = view::info(world, e)?;
    call_as(world, hook, ent, other, args)
}

/// As `call_full` on an entity as it was (`view::info` taken before its kill).
pub(super) fn call_as(world: &mut World, hook: Hook, ent: rsf_plugins::EntityInfo, other: Option<Entity>, args: Args) -> Option<rsf_plugins::HookOut> {
    let args = Args { other: other.and_then(|o| view::info(world, o)), ..args };
    let mut out = with_host(world, |h| h.entity_hook(hook, &ent, args))?;
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.queued.push(std::mem::take(&mut out.fx));
    }
    Some(out)
}

/// The container edits of `net_id` the last call queued, taken out of the queue (a hook whose
/// vanilla site goes on with the container applies them at once).
pub(super) fn take_container_sets(world: &mut World, net_id: u64) -> Vec<rsf_plugins::ContainerSet> {
    let Some(mut p) = world.get_resource_mut::<Plugins>() else { return Vec::new() };
    let Some(fx) = p.queued.last_mut() else { return Vec::new() };
    let (mine, rest) = std::mem::take(&mut fx.containers).into_iter().partition(|s| s.net_id == net_id);
    fx.containers = rest;
    mine
}

pub(super) fn simple(world: &mut World, hook: Hook, e: Entity) {
    if subscribed(hook) {
        call(world, hook, e, None, Args::default());
    }
}

/// A `Networkable` was added (`entity::networkable_added`): remembered until its creator has
/// finished it, see [`entity_spawned`].
pub(crate) fn note_spawned(world: &mut DeferredWorld, e: Entity) {
    if !subscribed(Hook::OnEntitySpawned) {
        return;
    }
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.spawned.push(e);
    }
}

/// OnEntitySpawned — end of BaseNetworkable.Spawn: our creators finish an entity with its
/// `SendNetworkUpdateImmediate`, which calls this; one that never sends fires at its kill or the
/// step's end (`flush_spawned`), whichever comes first.
pub fn entity_spawned(world: &mut World, e: Entity) {
    if !subscribed(Hook::OnEntitySpawned) {
        return;
    }
    let Some(mut p) = world.get_resource_mut::<Plugins>() else { return };
    let Some(i) = p.spawned.iter().position(|&s| s == e) else { return };
    p.spawned.remove(i);
    call(world, Hook::OnEntitySpawned, e, None, Args::default());
}

/// The step's spawns no `SendNetworkUpdateImmediate` reached.
pub(super) fn flush_spawned(world: &mut World) {
    let Some(mut p) = world.get_resource_mut::<Plugins>() else { return };
    let pending = std::mem::take(&mut p.spawned);
    for e in pending {
        simple(world, Hook::OnEntitySpawned, e);
    }
}

/// OnEntitySpawned for what exists when the host boots (the save's entities, the map's): Oxide's
/// plugins load before SaveRestore.Load, so vanilla fires it for each before OnServerInitialized.
/// In net id order (the save's).
/// A player's or player-type NPC's ServerInit (EnablePlayerCollider) comes first: a refusal
/// takes its colliders off. Its loaded items' OnItemAddedToContainer follow (`Load`), then a
/// player's OnPlayerSleep (BasePlayer.Load fromDisk clears Sleeping and calls StartSleeping).
pub(super) fn spawned_before_boot(world: &mut World) {
    let (spawned, collider) = (subscribed(Hook::OnEntitySpawned), subscribed(Hook::OnPlayerColliderEnable));
    if !(spawned || collider || subscribed(Hook::OnItemAddedToContainer) || subscribed(Hook::OnPlayerSleep)) {
        return;
    }
    let Some(index) = world.get_resource::<crate::entity::NetIndex>() else { return };
    let mut all: Vec<_> = index.0.iter().map(|(id, &e)| (id.0, e)).collect();
    all.sort_unstable_by_key(|&(id, _)| id);
    for (_, e) in all {
        let player = world.get::<crate::entity::player::Player>(e).is_some() || world.get::<crate::npc::Npc>(e).is_some();
        if collider && player && super::player_hooks::player_collider_enable(world, e) {
            crate::entity::colliders::remove_colliders(world, e);
        }
        if spawned {
            call(world, Hook::OnEntitySpawned, e, None, Args::default());
        }
        super::item_hooks::loaded_items(world, e);
        if player {
            player_sleep(world, e);
        }
    }
}

/// OnEntityKill — start of BaseNetworkable.Kill; true = a plugin cancelled the kill.
pub fn entity_kill(world: &mut World, e: Entity) -> bool {
    entity_spawned(world, e);
    subscribed(Hook::OnEntityKill) && call(world, Hook::OnEntityKill, e, None, Args::default())
}

/// OnEntityTakeDamage — Oxide's IOnBasePlayerHurt (start of BasePlayer.Hurt) and
/// IOnBaseCombatEntityHurt (start of BaseCombatEntity.Hurt, non-players). Plugins scale
/// `info.damage_types` in place; true = cancelled (Hurt returns at once).
pub fn take_damage(world: &mut World, e: Entity, info: &mut HitInfo) -> bool {
    if !subscribed(Hook::OnEntityTakeDamage) {
        return false;
    }
    let (position, bone, weapon_prefab) = hit_parts(world, info);
    let hit = Hit { damage: &mut info.damage_types.0, position, bone, weapon_prefab };
    call(world, Hook::OnEntityTakeDamage, e, info.initiator, Args { hit: Some(hit), ..Args::default() })
}

/// OnEntityDeath — BaseCombatEntity.Die of a living entity. Without a `HitInfo` the initiator is
/// its `lastAttacker`. The return is ignored, as are changes to the damage.
pub fn entity_death(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    if !subscribed(Hook::OnEntityDeath) {
        return;
    }
    match info {
        Some(info) => {
            let (position, bone, weapon_prefab) = hit_parts(world, info);
            let mut damage = info.damage_types.0;
            let hit = Hit { damage: &mut damage, position, bone, weapon_prefab };
            call(world, Hook::OnEntityDeath, e, info.initiator, Args { hit: Some(hit), ..Args::default() });
        }
        None => {
            let (by, _) = crate::combat::hurt::last_hit(world, e);
            call(world, Hook::OnEntityDeath, e, by, Args::default());
        }
    }
}

/// OnPlayerSleep — start of BasePlayer.StartSleeping (once not asleep).
pub fn player_sleep(world: &mut World, e: Entity) {
    simple(world, Hook::OnPlayerSleep, e);
}

/// OnPlayerSleepEnded — end of BasePlayer.EndSleeping.
pub fn player_sleep_ended(world: &mut World, e: Entity) {
    simple(world, Hook::OnPlayerSleepEnded, e);
}

/// OnPlayerRespawned — end of BasePlayer.RespawnAt.
pub fn player_respawned(world: &mut World, e: Entity) {
    simple(world, Hook::OnPlayerRespawned, e);
}

/// CanLootEntity(player, entity) — start of StorageContainer/ContainerIOEntity.PlayerOpenLoot and
/// in LootableCorpse.RPC_LootCorpse before its loot checks. True = a plugin returned non-null:
/// vanilla returns that bool unopened, so the loot does not open either way.
pub fn can_loot_entity(world: &mut World, player: Entity, target: Entity) -> bool {
    subscribed(Hook::CanLootEntity) && call(world, Hook::CanLootEntity, target, Some(player), Args::default())
}

/// OnLootEntity(player, entity) — PlayerLoot.StartLootingEntity, once the source is set.
pub fn loot_entity(world: &mut World, player: Entity, target: Entity) {
    if subscribed(Hook::OnLootEntity) {
        call(world, Hook::OnLootEntity, target, Some(player), Args::default());
    }
}

/// OnLootEntityEnd(player, entity) — start of the source's PlayerStoppedLooting.
pub fn loot_entity_end(world: &mut World, player: Entity, target: Entity) {
    if subscribed(Hook::OnLootEntityEnd) {
        call(world, Hook::OnLootEntityEnd, target, Some(player), Args::default());
    }
}

/// OnCollectiblePickup(collectible, player, eat) — start of CollectibleEntity.DoPickup once it
/// has items; true = a plugin returned non-null (no pickup). `items` is its `itemList`: plugins
/// change the amounts in place.
pub fn collectible_pickup(world: &mut World, e: Entity, player: Entity, eat: bool, items: &mut [HookItem]) -> bool {
    subscribed(Hook::OnCollectiblePickup)
        && call(world, Hook::OnCollectiblePickup, e, Some(player), Args { flag: eat.into(), items, ..Args::default() })
}

/// OnDispenserGather(dispenser, player, item) — ResourceDispenser.GiveResourceFromItem once the
/// item exists (`item`, changed in place by plugins); true = non-null: it is not given.
/// `gather_type` = `ResourceDispenser.gatherType`.
pub fn dispenser_gather(world: &mut World, e: Entity, player: Entity, gather_type: i32, item: &mut HookItem) -> bool {
    subscribed(Hook::OnDispenserGather)
        && call(world, Hook::OnDispenserGather, e, Some(player), Args { item: Some(item), flag: gather_type, ..Args::default() })
}

/// OnQuarryGather(quarry, item) — MiningQuarry.ProcessResources once the item exists; true =
/// non-null: the item is removed (the quarry stays on).
pub fn quarry_gather(world: &mut World, quarry: Entity, item: &mut HookItem) -> bool {
    subscribed(Hook::OnQuarryGather) && call(world, Hook::OnQuarryGather, quarry, None, Args { item: Some(item), ..Args::default() })
}

/// OnDispenserBonus(dispenser, player, item) —ResourceDispenser.AssignFinishBonus per created
/// item; a returned `Item` replaces it (the host copies it into `item`).
pub fn dispenser_bonus(world: &mut World, e: Entity, player: Entity, gather_type: i32, item: &mut HookItem) {
    if subscribed(Hook::OnDispenserBonus) {
        call(world, Hook::OnDispenserBonus, e, Some(player), Args { item: Some(item), flag: gather_type, ..Args::default() });
    }
}

/// OnDispenserGathered / OnDispenserBonusReceived(dispenser, player, item) — after
/// OnDispenserGather (null) / OnDispenserBonus and the ownership, before the give; `item` changes
/// in place.
pub fn dispenser_gathered(world: &mut World, hook: Hook, e: Entity, player: Entity, gather_type: i32, item: &mut HookItem) {
    if subscribed(hook) {
        call(world, hook, e, Some(player), Args { item: Some(item), flag: gather_type, ..Args::default() });
    }
}

/// OnCollectiblePickedup(collectible, player, item) — CollectibleEntity.DoPickup, per item just
/// before `GiveItem`; `item` changes in place.
pub fn collectible_pickedup(world: &mut World, e: Entity, player: Entity, item: &mut HookItem) {
    if subscribed(Hook::OnCollectiblePickedup) {
        call(world, Hook::OnCollectiblePickedup, e, Some(player), Args { item: Some(item), ..Args::default() });
    }
}

/// OnPlayerHealthChange(player, old, new) — start of BasePlayer.OnHealthChanged (the health setter
/// changed it: hurt, heals, metabolism, plugins); true = non-null: the rest of OnHealthChanged is
/// skipped (the value stays changed).
pub fn player_health_change(world: &mut World, e: Entity, old: f32, new: f32) -> bool {
    subscribed(Hook::OnPlayerHealthChange)
        && call(world, Hook::OnPlayerHealthChange, e, None, Args { position: [old, new, 0.0], ..Args::default() })
}

/// CanBuild(planner, construction, target) — Planner.DoBuild(CreateBuilding) once the target is
/// filled in; true = non-null: nothing is built. `target` = the socket/parent entity.
pub fn can_build(world: &mut World, planner: Entity, player: Entity, prefab: u32, target: Option<Entity>, position: [f32; 3]) -> bool {
    if !subscribed(Hook::CanBuild) {
        return false;
    }
    let third = target.and_then(|t| view::info(world, t));
    call(world, Hook::CanBuild, planner, Some(player), Args { third, prefab, position, ..Args::default() })
}

/// OnPayForPlacement(player, planner, construction) — start of Planner.PayForPlacement; non-null:
/// nothing is taken.
pub fn pay_for_placement(world: &mut World, planner: Entity, player: Entity, prefab: u32) -> bool {
    subscribed(Hook::OnPayForPlacement) && call(world, Hook::OnPayForPlacement, planner, Some(player), Args { prefab, ..Args::default() })
}

/// CanAffordToPlace(player, planner, construction) — Planner.CanAffordToPlace for a construction
/// (not a deployable) once the owner is known: a `bool` answers.
pub fn can_afford_to_place(world: &mut World, planner: Entity, player: Entity, prefab: u32) -> Option<bool> {
    if !subscribed(Hook::CanAffordToPlace) {
        return None;
    }
    call_out(world, Hook::CanAffordToPlace, planner, Some(player), Args { prefab, ..Args::default() }).1
}

/// OnEntityBuilt(planner, gameObject) —Planner.DoBuild(Target) once DoPlacement made `built`.
pub fn entity_built(world: &mut World, planner: Entity, player: Entity, built: Entity) {
    if subscribed(Hook::OnEntityBuilt) {
        let third = view::info(world, built);
        call(world, Hook::OnEntityBuilt, planner, Some(player), Args { third, ..Args::default() });
    }
}

pub(super) fn hit_parts(world: &World, info: &HitInfo) -> ([f32; 3], u32, u32) {
    let p = info.hit_position_world;
    let weapon = info.weapon.and_then(|w| world.get::<crate::entity::Networkable>(w));
    ([p.x, p.y, p.z], info.hit_bone, weapon.map_or(0, |n| n.prefab_id))
}
