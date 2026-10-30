//! `ClanChangeTracker`: the backend's change events, handled by the ClanManager's
//! `InvokeRandomized(HandleEvents, 1f, 0.25f, 0.1f)` — clan changes (`Client_CurrentClanChanged`
//! to its online members), invitations (`Client_ReceiveClanInvitation`), membership (the player's
//! `clanId` networked, `Client_CurrentClanChanged`) and clan chat (`chat.add2`).

use bevy_ecs::prelude::*;

use super::{Clans, manager};
use crate::entity::NetworkDirty;
use crate::entity::player::Player;
use crate::notify::rpc_to_player;
use crate::rand::UnityRandom;
use crate::sim::SimTime;

/// `InvokeRandomized(HandleEvents, 1f, 0.25f, 0.1f)`.
const FIRST: f32 = 1.0;
const PERIOD: f32 = 0.25;
const JITTER: f32 = 0.1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// `members`: the change touched `ClanDataSource.Members`.
    ClanChanged { clan: i64, members: bool },
    InvitationCreated { steam_id: u64, clan: i64 },
    /// `clan` 0: the player left.
    MembershipChanged { steam_id: u64, clan: i64 },
    Chat { clan: i64, steam_id: u64, name: String, message: String },
}

/// The invoke's schedule. Gotcha: vanilla draws the jitter from the global stream; a local
/// generator keeps it from shifting every other unpinned draw.
#[derive(Resource, Debug)]
struct Tracker {
    next: f32,
    jitter: UnityRandom,
}

/// Each frame: `HandleEvents` when due.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    if !world.contains_resource::<Tracker>() {
        world.insert_resource(Tracker { next: now + FIRST, jitter: UnityRandom::init_state(0x0C1A) });
    }
    let mut t = world.resource_mut::<Tracker>();
    if now < t.next {
        return;
    }
    let late = now - t.next;
    let jitter = t.jitter.range(-JITTER, JITTER);
    t.next = now + PERIOD - late % PERIOD + jitter;
    handle_events(world);
}

/// port: ClanChangeTracker.HandleEvents — clan changes (merged per clan), invitations,
/// membership, then chat.
fn handle_events(world: &mut World) {
    let Some(events) = world.get_resource_mut::<Clans>().map(|mut c| std::mem::take(&mut c.events)) else {
        return;
    };
    if events.is_empty() {
        return;
    }
    let Some(cm) = manager(world) else { return };
    let mut changed: Vec<i64> = Vec::new();
    for e in &events {
        if let Event::ClanChanged { clan, .. } = e
            && !changed.contains(clan)
        {
            changed.push(*clan);
        }
    }
    for clan in changed {
        on_clan_changed(world, cm, clan);
    }
    for e in &events {
        if let Event::InvitationCreated { steam_id, clan } = e
            && let Some(p) = online(world, *steam_id)
        {
            rpc_to_player(world, cm, p, "Client_ReceiveClanInvitation", clan.to_le_bytes().to_vec());
        }
    }
    for e in &events {
        if let Event::MembershipChanged { steam_id, .. } = e
            && let Some(p) = crate::team::player_entity(world, *steam_id)
        {
            world.entity_mut(p).insert(NetworkDirty);
            rpc_to_player(world, cm, p, "Client_CurrentClanChanged", Vec::new());
        }
    }
    for e in events {
        if let Event::Chat { clan, steam_id, name, message } = e {
            chat(world, clan, steam_id, &name, &message);
        }
    }
}

/// A connected player with that SteamID.
fn online(world: &mut World, steam_id: u64) -> Option<Entity> {
    crate::team::player_entity(world, steam_id).filter(|&p| world.get::<Player>(p).is_some_and(|p| p.owner.is_some()))
}

fn member_players(world: &mut World, clan: i64) -> Vec<Entity> {
    let ids: Vec<u64> = world
        .get_resource::<Clans>()
        .and_then(|c| c.clans.get(&clan))
        .map(|c| c.members.iter().map(|m| m.steam_id).collect())
        .unwrap_or_default();
    ids.into_iter().filter_map(|u| online(world, u)).collect()
}

/// port: ClanManager.OnClanChanged — `Client_CurrentClanChanged` to every online member.
fn on_clan_changed(world: &mut World, cm: Entity, clan: i64) {
    for p in member_players(world, clan) {
        rpc_to_player(world, cm, p, "Client_CurrentClanChanged", Vec::new());
    }
}

/// port: ClanChangeTracker.HandleChatMessageEvent — `chat.add2` (channel 5) to online members.
fn chat(world: &mut World, clan: i64, steam_id: u64, name: &str, message: &str) {
    let color = crate::conn::chat_say::name_color_of(world, steam_id);
    let args = ["5".to_owned(), steam_id.to_string(), message.to_owned(), name.to_owned(), color.to_owned(), "1".to_owned()];
    for p in member_players(world, clan) {
        crate::entity::rpc::command(world, p, "chat.add2", &args);
    }
}
