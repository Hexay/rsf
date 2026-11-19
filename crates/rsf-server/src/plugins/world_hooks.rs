//! Oxide hooks on world actions: switches, doors, locks, crates, demolish/rotate, wounding,
//! pickups, ServerUsers, the tick (docs/server/PLUGINS-HOOKS.md). As `hooks`: each starts with
//! its `subscribed` bit; a `bool` return = a plugin returned non-null (the vanilla method returns).
//! Slots: dotnet/RsfHost/WorldHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, HookItem, subscribed};

use super::action_hooks::with_hit;
use super::hooks::{call, call_out};
use super::{Plugins, with_host};
use crate::combat::hit::HitInfo;

/// `hook(e, other)` when subscribed.
fn pair(world: &mut World, hook: Hook, e: Entity, other: Entity) -> bool {
    subscribed(hook) && call(world, hook, e, Some(other), Args::default())
}

/// A hook with no entity (RustCore's ServerUsers pass-throughs, OnTick).
pub(super) fn world_call(world: &mut World, hook: Hook, args: Args) -> bool {
    let ent = rsf_plugins::EntityInfo::default();
    let Some(mut out) = with_host(world, |h| h.entity_hook(hook, &ent, args)) else { return false };
    if let Some(mut p) = world.get_resource_mut::<Plugins>() {
        p.queued.push(std::mem::take(&mut out.fx));
    }
    out.handled
}

/// OnLootPlayer(target, looter) — BasePlayer.RPC_LootPlayer, loot started.
pub fn loot_player(world: &mut World, target: Entity, looter: Entity) {
    pair(world, Hook::OnLootPlayer, target, looter);
}

/// OnStructureRotate(block, player) — BuildingBlock.DoRotation past its checks.
pub fn structure_rotate(world: &mut World, block: Entity, player: Entity) -> bool {
    pair(world, Hook::OnStructureRotate, block, player)
}

/// OnRocketLaunched(player, entity) — BaseLauncher.SV_Launch, the projectile spawned.
pub fn rocket_launched(world: &mut World, player: Entity, rocket: Entity) {
    pair(world, Hook::OnRocketLaunched, player, rocket);
}

/// OnDoorOpened(door, player) — end of Door.RPC_OpenDoor.
pub fn door_opened(world: &mut World, door: Entity, player: Entity) {
    pair(world, Hook::OnDoorOpened, door, player);
}

/// OnTurretAuthorize(turret, player) — AutoTurret.AddSelfAuthorize past its checks.
pub fn turret_authorize(world: &mut World, turret: Entity, player: Entity) -> bool {
    pair(world, Hook::OnTurretAuthorize, turret, player)
}

/// OnSwitchToggle(entity, player) — start of ElectricSwitch.RPC_Switch; OnSwitchToggled at its end.
pub fn switch_toggle(world: &mut World, e: Entity, player: Entity, done: bool) -> bool {
    pair(world, if done { Hook::OnSwitchToggled } else { Hook::OnSwitchToggle }, e, player)
}

/// CanHackCrate(player, crate) — HackableLockedCrate.RPC_Hack, not hacking yet.
pub fn can_hack_crate(world: &mut World, player: Entity, crate_: Entity) -> bool {
    pair(world, Hook::CanHackCrate, player, crate_)
}

/// CanPickupLock(player, lock) — BaseLock.RPC_TakeLock past its checks.
pub fn can_pickup_lock(world: &mut World, player: Entity, lock: Entity) -> bool {
    pair(world, Hook::CanPickupLock, player, lock)
}

/// OnStructureDemolish(entity, player, immediate) — DecayEntity.DoDemolish / DoImmediateDemolish
/// past their checks.
pub fn structure_demolish(world: &mut World, e: Entity, player: Entity, immediate: bool) -> bool {
    subscribed(Hook::OnStructureDemolish)
        && call(world, Hook::OnStructureDemolish, e, Some(player), Args { ints: [immediate as i32, 0, 0], ..Args::default() })
}

/// OnCodeEntered(lock, player, code) — CodeLock.UnlockWithCode, code read.
pub fn code_entered(world: &mut World, lock: Entity, player: Entity, code: &str) -> bool {
    subscribed(Hook::OnCodeEntered) && call(world, Hook::OnCodeEntered, lock, Some(player), Args { text: code, ..Args::default() })
}

/// `hook(e)`: OnEntityGroundMissing, OnSupplyDropLanded, OnCrateHack, OnPlayerRecover.
pub fn single(world: &mut World, hook: Hook, e: Entity) -> bool {
    subscribed(hook) && call(world, hook, e, None, Args::default())
}

/// OnActiveItemChanged(player, old, new) — end of BasePlayer.UpdateActiveItem (items by uid).
pub fn active_item_changed(world: &mut World, player: Entity, old: u64, new: u64) {
    if subscribed(Hook::OnActiveItemChanged) {
        call(world, Hook::OnActiveItemChanged, player, None, Args { value: old, value2: new, ..Args::default() });
    }
}

/// OnItemPickup(item, player, worldItem) — WorldItem.Pickup past its checks.
pub fn item_pickup(world: &mut World, world_item: Entity, player: Entity, mut item: HookItem) -> bool {
    subscribed(Hook::OnItemPickup)
        && call(world, Hook::OnItemPickup, world_item, Some(player), Args { item: Some(&mut item), ..Args::default() })
}

/// OnGrowableGathered(growable, item, player) — GrowableEntity.GiveFruit, item made; amount and
/// skin changed in place.
pub fn growable_gathered(world: &mut World, plant: Entity, player: Entity, item: &mut HookItem) {
    if subscribed(Hook::OnGrowableGathered) {
        call(world, Hook::OnGrowableGathered, plant, Some(player), Args { item: Some(item), ..Args::default() });
    }
}

/// OnItemDropped(item, worldEntity) — Item.Drop, the world object made.
pub fn item_dropped(world: &mut World, dropped: Entity, item: &crate::item::Item) {
    if subscribed(Hook::OnItemDropped) {
        let mut h = HookItem { item_id: item.itemid, amount: item.amount, skin: item.skin };
        call(world, Hook::OnItemDropped, dropped, None, Args { item: Some(&mut h), value: item.uid, ..Args::default() });
    }
}

/// OnRunPlayerMetabolism(metabolism, player, delta) — start of PlayerMetabolism.RunMetabolism;
/// non-null skips it.
pub fn run_player_metabolism(world: &mut World, player: Entity, delta: f32) -> bool {
    subscribed(Hook::OnRunPlayerMetabolism)
        && call(world, Hook::OnRunPlayerMetabolism, player, None, Args { position: [delta, 0.0, 0.0], ..Args::default() })
}

/// CanBeWounded(player, info) — start of BasePlayer.EligibleForWounding: a `bool` is the answer.
pub fn can_be_wounded(world: &mut World, player: Entity, info: &HitInfo) -> Option<bool> {
    if !subscribed(Hook::CanBeWounded) {
        return None;
    }
    let mut info = info.clone();
    let (position, bone, weapon_prefab) = super::hooks::hit_parts(world, &info);
    let hit = rsf_plugins::Hit { damage: &mut info.damage_types.0, position, bone, weapon_prefab };
    call_out(world, Hook::CanBeWounded, player, info.initiator, Args { hit: Some(hit), ..Args::default() }).1
}

/// OnPlayerWound(player, info) — BasePlayer.BecomeWounded, not wounded yet.
pub fn player_wound(world: &mut World, player: Entity, info: Option<&HitInfo>) -> bool {
    if !subscribed(Hook::OnPlayerWound) {
        return false;
    }
    match info {
        Some(info) => with_hit(world, Hook::OnPlayerWound, player, &mut info.clone()),
        None => call(world, Hook::OnPlayerWound, player, None, Args::default()),
    }
}

/// RustCore's OnServerUserSet (→ OnPlayerBanned/OnUserBanned for the Banned group) — end of
/// ServerUsers.Set, after its Remove (which fires OnServerUserRemove).
pub fn server_user_set(world: &mut World, id: u64, group: i32, name: &str, notes: &str, expiry: i64) {
    server_user_remove(world, id);
    if subscribed(Hook::OnServerUserSet) {
        let text = format!("{name}\n{notes}");
        world_call(world, Hook::OnServerUserSet, Args { value: id, value2: expiry as u64, ints: [group, 0, 0], text: &text, ..Args::default() });
    }
}

/// RustCore's OnServerUserRemove (→ OnPlayerUnbanned/OnUserUnbanned) — ServerUsers.Remove.
pub fn server_user_remove(world: &mut World, id: u64) {
    if subscribed(Hook::OnServerUserRemove) {
        world_call(world, Hook::OnServerUserRemove, Args { value: id, ..Args::default() });
    }
}

/// Sim time of the next ServerMgr.DoTick.
#[derive(Resource)]
pub(super) struct NextTick(f64);

/// OnTick — ServerMgr.DoTick: `InvokeRepeating(DoTick, 1, 1 / server.tickrate)` from the server's
/// start (OpenConnection), caught up at each `frame`.
pub fn tick(world: &mut World) {
    let now = world.resource::<crate::sim::SimTime>().now.as_secs_f64();
    let period = 1.0 / f64::from(world.resource::<crate::config::ServerConfig>().tickrate.max(1));
    let mut next = world.get_resource::<NextTick>().map_or(now + 1.0, |n| n.0);
    while next <= now {
        next += period;
        if subscribed(Hook::OnTick) {
            world_call(world, Hook::OnTick, Args::default());
        }
    }
    world.insert_resource(NextTick(next));
}
