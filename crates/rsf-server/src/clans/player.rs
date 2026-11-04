//! A player's clan: `BasePlayer.LoadClanInfo` on ClientReady (and for sleepers at boot),
//! `UpdateClanLastSeen` on disconnect and every ~300 s while awake.

use bevy_ecs::prelude::*;

use super::{ClanId, Clans, now};
use crate::entity::player::{Player, flags};
use crate::sim::SimTime;

/// `InvokeRandomized(UpdateClanLastSeen, 300f, 300f, 60f)`.
const LAST_SEEN_PERIOD: f32 = 300.0;
const LAST_SEEN_RANDOM: f32 = 60.0;

/// The pending `UpdateClanLastSeen` invoke, sim seconds.
#[derive(Component, Debug, Clone, Copy)]
pub struct LastSeenInvoke(f32);

fn userid(world: &World, p: Entity) -> u64 {
    world.get::<Player>(p).map_or(0, |pl| pl.userid)
}

pub fn clan_id(world: &World, p: Entity) -> i64 {
    world.get::<ClanId>(p).map_or(0, |c| c.0)
}

/// `clanId = id`. Only a member carries the component, so clanless players keep their archetype
/// (see docs/server/CLANS.md § Determinism).
pub(super) fn set_clan_id(world: &mut World, p: Entity, id: i64) {
    if id == 0 {
        if world.get::<ClanId>(p).is_some() {
            world.entity_mut(p).remove::<ClanId>();
        }
    } else {
        world.entity_mut(p).insert(ClanId(id));
    }
}

/// port: BasePlayer.LoadClanInfo — `GetByMember`; then `SendNetworkUpdate` and, connected,
/// `UpdateClanLastSeen`. A backend error is logged (vanilla retries in 45–75 s; not ported).
pub fn load_clan_info(world: &mut World, p: Entity) {
    if !world.contains_resource::<Clans>() {
        return;
    }
    let (steam_id, t) = (userid(world, p), now(world));
    let found = world.resource_mut::<Clans>().backend.get_by_member(steam_id, t);
    let id = match found {
        Ok(Ok(id)) => id,
        Ok(Err(super::ClanResult::NoClan)) => 0,
        Ok(Err(r)) => return tracing::warn!("failed to find clan for {steam_id}: {r:?}"),
        Err(e) => return tracing::warn!("clan lookup for {steam_id}: {e}"),
    };
    set_clan_id(world, p, id);
    crate::deployable::ctx::update(world, p);
    if world.get::<Player>(p).is_some_and(|pl| pl.owner.is_some()) {
        update_clan_last_seen(world, p);
    }
}

/// port: BasePlayer.UpdateClanLastSeen — the member's `seen`; a clan gone reloads the player's.
pub fn update_clan_last_seen(world: &mut World, p: Entity) {
    let id = clan_id(world, p);
    if id == 0 || !world.contains_resource::<Clans>() {
        return;
    }
    let (steam_id, t) = (userid(world, p), now(world));
    let backend = &mut world.resource_mut::<Clans>().into_inner().backend;
    let r = match backend.get(id, t) {
        Ok(Ok(_)) => backend.update_last_seen(id, steam_id, t).map(|_| true),
        Ok(Err(_)) => Ok(false),
        Err(e) => Err(e),
    };
    match r {
        Ok(true) => {}
        Ok(false) => load_clan_info(world, p),
        Err(e) => tracing::warn!("failed to update clan last seen for {steam_id}: {e}"),
    }
}

/// port: ClanManager.LoadClanInfoForSleepers — each disconnected sleeper's clan (`clanId` only;
/// vanilla's `SendNetworkUpdate` there is the manager's).
pub fn load_for_sleepers(world: &mut World) {
    let mut q = world.query::<(Entity, &Player)>();
    let mut sleepers: Vec<(u64, Entity)> =
        q.iter(world).filter(|(_, p)| p.owner.is_none() && p.has(flags::SLEEPING)).map(|(e, p)| (p.userid, e)).collect();
    sleepers.sort();
    let t = now(world);
    for (steam_id, e) in sleepers {
        if world.get::<ClanId>(e).is_some() {
            continue;
        }
        let found = world.resource_mut::<Clans>().backend.get_by_member(steam_id, t);
        match found {
            Ok(Ok(id)) => set_clan_id(world, e, id),
            Ok(Err(super::ClanResult::NoClan)) => {}
            Ok(Err(r)) => tracing::warn!("failed to find clan for {steam_id}: {r:?}"),
            Err(e) => tracing::warn!("clan lookup for {steam_id}: {e}"),
        }
    }
}

/// port: BasePlayer.EndSleeping's `InvokeRandomized(UpdateClanLastSeen, …)` (StartSleeping
/// cancels it: [`last_seen_frame`] drops it from a sleeper).
pub fn on_end_sleeping(world: &mut World, p: Entity) {
    if world.contains_resource::<Clans>() && clan_id(world, p) != 0 {
        let at = world.resource::<SimTime>().seconds() + LAST_SEEN_PERIOD;
        world.entity_mut(p).insert(LastSeenInvoke(at));
    }
}

/// port: BasePlayer.OnDisconnected's `UpdateClanLastSeen`.
pub fn on_disconnected(world: &mut World, p: Entity) {
    update_clan_last_seen(world, p);
}

/// Runs the due `UpdateClanLastSeen` invokes.
pub fn last_seen_frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let Some(mut q) = world.try_query::<(Entity, &LastSeenInvoke)>() else {
        return;
    };
    let due: Vec<Entity> = q.iter(world).filter(|(_, i)| now >= i.0).map(|(e, _)| e).collect();
    for e in due {
        if world.get::<Player>(e).is_none_or(|p| p.has(flags::SLEEPING)) {
            world.entity_mut(e).remove::<LastSeenInvoke>();
            continue;
        }
        let jitter = world.resource_mut::<super::Clans>().jitter(LAST_SEEN_RANDOM);
        world.entity_mut(e).insert(LastSeenInvoke(now + LAST_SEEN_PERIOD + jitter));
        update_clan_last_seen(world, e);
    }
}
