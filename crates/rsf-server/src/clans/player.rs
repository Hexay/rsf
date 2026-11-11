//! A player's clan: `BasePlayer.LoadClanInfo` on ClientReady (and for sleepers at boot),
//! `UpdateClanLastSeen` on disconnect and every ~300 s while awake.

use bevy_ecs::prelude::*;

use super::{Clans, now};
use crate::entity::player::{Player, flags};
use crate::sim::SimTime;

/// `InvokeRandomized(UpdateClanLastSeen, 300f, 300f, 60f)`.
const LAST_SEEN_PERIOD: f32 = 300.0;
const LAST_SEEN_RANDOM: f32 = 60.0;

fn userid(world: &World, p: Entity) -> u64 {
    world.get::<Player>(p).map_or(0, |pl| pl.userid)
}

pub fn clan_id(world: &World, p: Entity) -> i64 {
    world.get_resource::<Clans>().and_then(|c| c.clan_ids.get(&p).copied()).unwrap_or(0)
}

/// `clanId = id`.
pub(super) fn set_clan_id(world: &mut World, p: Entity, id: i64) {
    let mut c = world.resource_mut::<Clans>();
    if id == 0 {
        c.clan_ids.remove(&p);
    } else {
        c.clan_ids.insert(p, id);
    }
}

/// port: BasePlayer.LoadClanInfo — `GetByMember`; then `SendNetworkUpdate` and, connected,
/// `UpdateClanLastSeen`. A backend error is logged (vanilla retries in 45–75 s; not ported).
#[crate::probe::hit]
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
#[crate::probe::hit]
pub fn update_clan_last_seen(world: &mut World, p: Entity) {
    let id = clan_id(world, p);
    if id == 0 {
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
#[crate::probe::hit]
pub fn load_for_sleepers(world: &mut World) {
    let mut q = world.query::<(Entity, &Player)>();
    let mut sleepers: Vec<(u64, Entity)> =
        q.iter(world).filter(|(_, p)| p.owner.is_none() && p.has(flags::SLEEPING)).map(|(e, p)| (p.userid, e)).collect();
    sleepers.sort();
    let t = now(world);
    for (steam_id, e) in sleepers {
        if clan_id(world, e) != 0 {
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
#[crate::probe::hit]
pub fn on_end_sleeping(world: &mut World, p: Entity) {
    if clan_id(world, p) != 0 {
        let at = world.resource::<SimTime>().seconds() + LAST_SEEN_PERIOD;
        world.resource_mut::<Clans>().last_seen_at.insert(p, at);
    }
}

/// port: BasePlayer.OnDisconnected's `UpdateClanLastSeen`.
#[crate::probe::hit]
pub fn on_disconnected(world: &mut World, p: Entity) {
    update_clan_last_seen(world, p);
}

/// Runs the due `UpdateClanLastSeen` invokes; forgets despawned players.
pub fn last_seen_frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let Some(c) = world.get_resource::<Clans>() else {
        return;
    };
    let gone: Vec<Entity> = c.clan_ids.keys().copied().filter(|&e| world.get::<Player>(e).is_none()).collect();
    let due: Vec<Entity> = c.last_seen_at.iter().filter(|&(_, &at)| now >= at).map(|(&e, _)| e).collect();
    let mut c = world.resource_mut::<Clans>();
    for e in &gone {
        c.clan_ids.remove(e);
        c.last_seen_at.remove(e);
    }
    for e in due {
        let awake = world.get::<Player>(e).is_some_and(|p| !p.has(flags::SLEEPING));
        let mut c = world.resource_mut::<Clans>();
        if !awake || !c.clan_ids.contains_key(&e) {
            c.last_seen_at.remove(&e);
            continue;
        }
        let at = now + LAST_SEEN_PERIOD + c.jitter(LAST_SEEN_RANDOM);
        c.last_seen_at.insert(e, at);
        update_clan_last_seen(world, e);
    }
}
