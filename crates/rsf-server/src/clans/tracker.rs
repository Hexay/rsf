//! port: ClanChangeTracker — the backend's change events, queued and handled on the manager's
//! `InvokeRandomized(HandleEvents, 1, 0.25, 0.1)`: `Client_CurrentClanChanged` to the online
//! members of a changed clan and to a player whose membership changed, `Client_ReceiveClanInvitation`
//! to an invitee, clan chat (`chat.rs`). No companion (app) broadcasts.

use bevy_ecs::prelude::*;

use super::{Clans, manager};
use crate::deployable::ctx::{Args, rpc_player};
use crate::entity::player::Player;

#[derive(Debug, Default)]
pub struct Events {
    /// `_clanChangedEvents`: one per clan, sources merged.
    pub changed: Vec<(i64, u32)>,
    pub disbanded: Vec<i64>,
    /// (invitee, clan)
    pub invitations: Vec<(u64, i64)>,
    /// (player, clan or 0)
    pub membership: Vec<(u64, i64)>,
    /// `_chatMessageEvents`, by time.
    pub chat: Vec<super::chat::ChatEvent>,
}

impl Events {
    /// port: ClanChangeTracker.ClanChanged
    #[crate::probe::hit]
    pub fn clan_changed(&mut self, id: i64, sources: u32) {
        match self.changed.iter_mut().find(|(c, _)| *c == id) {
            Some((_, s)) => *s |= sources,
            None => self.changed.push((id, sources)),
        }
    }

    /// port: ClanChangeTracker.MembershipChanged
    #[crate::probe::hit]
    pub fn membership_changed(&mut self, steam_id: u64, clan_id: i64) {
        self.membership.push((steam_id, clan_id));
    }
}

/// port: ClanChangeTracker.HandleEvents
#[crate::probe::hit]
pub fn handle_events(world: &mut World) {
    let ev = std::mem::take(&mut world.resource_mut::<Clans>().backend.events);
    for (id, _) in ev.changed {
        on_clan_changed(world, id);
    }
    for (steam_id, id) in ev.invitations {
        send_clan_invitation(world, steam_id, id);
    }
    for (steam_id, id) in ev.membership {
        membership_changed(world, steam_id, id);
    }
    for chat in ev.chat {
        super::chat::handle(world, chat);
    }
}

/// port: ClanManager.OnClanChanged — one `Client_CurrentClanChanged` to every connected member.
#[crate::probe::hit]
fn on_clan_changed(world: &mut World, id: i64) {
    let Some(members) = world.resource::<Clans>().backend.try_get(id).map(|c| c.members.clone()) else {
        return;
    };
    let Some(m) = manager(world) else { return };
    for member in members {
        if let Some(p) = connected(world, member.steam_id) {
            rpc_player(world, m, p, "Client_CurrentClanChanged", Args::new());
        }
    }
}

/// port: ClanManager.SendClanInvitation
#[crate::probe::hit]
fn send_clan_invitation(world: &mut World, steam_id: u64, id: i64) {
    let (Some(p), Some(m)) = (connected(world, steam_id), manager(world)) else {
        return;
    };
    rpc_player(world, m, p, "Client_ReceiveClanInvitation", Args::new().u64(id as u64));
}

/// port: ClanChangeTracker.HandleMembershipChanged — the player's `clanId` (an immediate
/// update), `Client_CurrentClanChanged` when connected. No achievements (community server).
#[crate::probe::hit]
fn membership_changed(world: &mut World, steam_id: u64, id: i64) {
    let Some(p) = crate::teams::find_player(world, steam_id) else {
        return;
    };
    super::player::set_clan_id(world, p, id);
    crate::entity::network::send_network_update_immediate(world, p);
    if world.get::<Player>(p).is_some_and(|pl| pl.owner.is_some())
        && let Some(m) = manager(world)
    {
        rpc_player(world, m, p, "Client_CurrentClanChanged", Args::new());
    }
    if world.resource::<Clans>().backend.try_get(id).is_none() {
        super::player::load_clan_info(world, p);
    }
}

/// port: BasePlayer.FindByID
#[crate::probe::hit]
pub fn connected(world: &World, steam_id: u64) -> Option<Entity> {
    crate::admin::find_by_id(world, steam_id).filter(|&e| is_connected(world, e))
}

/// port: BasePlayer.get_IsConnected — `net.connection != null`.
#[crate::probe::hit]
pub fn is_connected(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.owner.is_some())
}
