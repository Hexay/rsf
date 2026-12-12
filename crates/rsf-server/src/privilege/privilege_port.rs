//! `BuildingPrivlidge` leftovers (BuildingPrivlidge.cs:285-312, 345-371, 417-433, 554-567,
//! 631-715, 964-1020, 1120). Breadth pass: unwired; `cupboard::recalculate_group_upkeep` inlines
//! the prune/trim for the live server.

use bevy_ecs::prelude::*;

use super::convars::UpkeepConvars;
use super::cupboard::Privilege;

/// `BuildingPrivlidge.raidStatusSet` (softcore raid window), insertion order.
#[derive(Resource, Debug, Clone, Default)]
pub struct RaidStatusSet(pub Option<Vec<Entity>>);

/// port: BuildingPrivlidge.CalculateUpkeepPeriodMinutes — server side: `decay.upkeep_period_minutes`.
#[crate::probe::hit]
pub fn calculate_upkeep_period_minutes(cv: &UpkeepConvars) -> f32 {
    cv.upkeep_period_minutes
}

/// port: BuildingPrivlidge.GetGroupUpkeepMultiplier
#[crate::probe::hit]
pub fn get_group_upkeep_multiplier(p: &Privilege) -> f32 {
    p.group_multiplier
}

/// port: BuildingPrivlidge.GetGroupAuthCount
#[crate::probe::hit]
pub fn get_group_auth_count(p: &Privilege) -> i32 {
    p.group_auth_count
}

/// port: BuildingPrivlidge.IsAuthed(BasePlayer) — by `userID`.
#[crate::probe::hit]
pub fn is_authed_player(p: &Privilege, user_id: u64) -> bool {
    p.is_authed(user_id)
}

/// port: BuildingPrivlidge.CanUseNetworkCache — never.
#[crate::probe::hit]
pub fn can_use_network_cache() -> bool {
    false
}

/// port: BuildingPrivlidge.ResetState — after `base.ResetState()` (DecayEntity's, the caller's).
#[crate::probe::hit]
pub fn reset_state(p: &mut Privilege) {
    p.authorized.clear();
    p.group_multiplier = 1.0;
    p.group_auth_count = 0;
    p.recent.clear();
}

/// `recentGroupMembers[user] = now`.
/// TODO(exact): C# Dictionary order after removes (freed slots are reused); ours appends.
fn set_recent(p: &mut Privilege, user: u64, now: u32) {
    match p.recent.iter_mut().find(|(id, _)| *id == user) {
        Some(r) => r.1 = now,
        None => p.recent.push((user, now)),
    }
}

/// port: BuildingPrivlidge.RefreshDoorGroupMembers(List,UInt32)
#[crate::probe::hit]
pub fn refresh_door_group_members_users(p: &mut Privilege, users: &[u64], now: u32) {
    for &u in users {
        if !p.authorized.contains(u) {
            set_recent(p, u, now);
        }
    }
}

/// port: BuildingPrivlidge.RefreshDoorGroupMembers(UInt32) — `locks` = each building door's
/// `CodeLock` (`whitelistPlayers`, `guestPlayers`), in `building.doors` order; `None` = no building.
#[crate::probe::hit]
pub fn refresh_door_group_members(p: &mut Privilege, cv: &UpkeepConvars, locks: Option<&[(Vec<u64>, Vec<u64>)]>, now: u32) {
    if !cv.group_count_locks {
        return;
    }
    let Some(locks) = locks else { return };
    for (whitelist, guests) in locks {
        if (whitelist.len() + guests.len()) as i32 > cv.lock_min_users {
            refresh_door_group_members_users(p, whitelist, now);
            refresh_door_group_members_users(p, guests, now);
        }
    }
}

/// port: BuildingPrivlidge.PruneGroupMembers — drop authorised and out-of-window members, then trim.
#[crate::probe::hit]
pub fn prune_group_members(p: &mut Privilege, cv: &UpkeepConvars, now: u32) {
    if p.recent.is_empty() {
        return;
    }
    let window = crate::math::cast::f32_i64((cv.group_window_hours * 3600.0).max(0.0));
    let authed = p.authorized.clone();
    p.recent.retain(|&(id, t)| {
        let age = now as i64 - t as i64;
        !authed.contains(id) && !(age >= window || age < 0)
    });
    trim_group_members_to_max(p, cv);
}

/// port: BuildingPrivlidge.TrimGroupMembersToMax — drop the oldest (first strictly smallest) until at most the cap.
#[crate::probe::hit]
pub fn trim_group_members_to_max(p: &mut Privilege, cv: &UpkeepConvars) {
    let max = cv.group_history_max.max(0) as usize;
    while p.recent.len() > max {
        let mut best: Option<(usize, u32)> = None;
        for (i, &(_, t)) in p.recent.iter().enumerate() {
            if best.is_none_or(|(_, bt)| t < bt) {
                best = Some((i, t));
            }
        }
        match best {
            Some((i, _)) => {
                p.recent.remove(i);
            }
            None => break,
        }
    }
}

/// port: BuildingPrivlidge.EnsurePrimary — false when another cupboard dominates the building
/// (vanilla then `Kill(DestroyMode.Gib)`s this one; the caller does).
#[crate::probe::hit]
pub fn ensure_primary(world: &World, e: Entity, building: u32) -> bool {
    match super::lookup::dominating(world, building) {
        Some(d) => d == e,
        None => true,
    }
}

/// `_threadSafeCounter`: the frame `GetOrUpdateProtectedMinutes` last recomputed on.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ProtectedCalcFrame(pub i32);

/// port: BuildingPrivlidge.GetOrUpdateProtectedMinutes — with parallel saves, recompute once per
/// frame past `nextProtectedCalcTime`; else `GetProtectedMinutes()` (`upkeep::protected_minutes`).
#[crate::probe::hit]
pub fn get_or_update_protected_minutes(world: &mut World, tc: Entity, use_parallel_saves: bool, real_time: f32, frame_count: i32) -> f32 {
    if !use_parallel_saves {
        return super::upkeep::protected_minutes(world, tc, false);
    }
    let Some(p) = world.get::<Privilege>(tc) else { return 0.0 };
    if real_time >= p.next_protected_calc {
        let last = world.get::<ProtectedCalcFrame>(tc).map_or(0, |c| c.0);
        if last != frame_count {
            let m = super::upkeep::calculate_protected_minutes(world, tc);
            world.entity_mut(tc).insert(ProtectedCalcFrame(frame_count));
            if let Some(mut p) = world.get_mut::<Privilege>(tc) {
                p.protected_minutes = m;
                p.next_protected_calc = real_time + 60.0;
            }
        }
    }
    world.get::<Privilege>(tc).map_or(0.0, |p| p.protected_minutes)
}

/// port: BuildingPrivlidge.OnServerInit_Softcore — join `raidStatusSet`; true = softcore, so
/// vanilla invokes `UpdateRaidableFlag` in 0.25 s (the caller schedules it).
#[crate::probe::hit]
pub fn on_server_init_softcore(set: &mut RaidStatusSet, e: Entity, softcore: bool) -> bool {
    let v = set.0.get_or_insert_with(Vec::new);
    if !v.contains(&e) {
        v.push(e);
    }
    softcore
}

/// port: BuildingPrivlidge.OnDestroyShared_Softcore
#[crate::probe::hit]
pub fn on_destroy_shared_softcore(set: &mut RaidStatusSet, e: Entity) {
    if let Some(v) = &mut set.0 {
        v.retain(|&x| x != e);
    }
}

/// port: BuildingPrivlidge.DestroyShared — after `base.DestroyShared()` (the caller's): leave
/// `InvisibleAuthGrid`, then the softcore set.
/// TODO(exact): `IsInvisibleAuth` / `InvisibleAuthGrid` aren't modelled.
#[crate::probe::hit]
pub fn destroy_shared(set: &mut RaidStatusSet, e: Entity) {
    on_destroy_shared_softcore(set, e);
}
