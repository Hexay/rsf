//! `RelationshipManager` reputation, counts and old-contact eviction, and the singleton/DB
//! plumbing (RelationshipManager.cs:465-483, 673-731, 773-776, 835-862, 956-972, 1027-1034,
//! 1168-1212, 1291-1298), plus `BasePlayer.reputation` / `requestingReputationUpdate`.
//! `UpdateReputations` runs from `contacts::frame`; the rest is unwired.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::RelationshipManagerPlayerRelationships;

use super::contacts::{Contacts, kind};
use crate::entity::NetworkDirty;
use crate::entity::player::Player;

/// `RelationshipType.Friend`.
pub const FRIEND: i32 = 2;
/// `relationshipmanager.forgetafterminutes`.
pub const FORGET_AFTER_MINUTES: i32 = 960;
/// `relationshipmanager.maxplayerrelationships`.
pub const MAX_PLAYER_RELATIONSHIPS: i32 = 128;
/// `relationshipmanager.contacts`.
pub const CONTACTS: bool = true;

/// `BasePlayer.reputation` and `requestingReputationUpdate`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reputation {
    pub value: i32,
    pub requesting_update: bool,
}

/// `RelationshipManager.lastReputationUpdateIndex` and `startingReputation` (0), and
/// `ServerInstance` / `Database` (the relationship.289.db path once opened).
#[derive(Resource, Debug, Clone, Default)]
pub struct ManagerState {
    pub last_reputation_update_index: usize,
    /// `activePlayerList`'s order, as of the last `UpdateReputations`.
    pub active: Vec<Entity>,
    pub starting_reputation: i32,
    pub server_instance: Option<Entity>,
    pub database: Option<String>,
    /// Next `UpdateReputations` run ([`reputation_frame`]'s clock).
    pub next_reputation: Option<f64>,
}

/// `InvokeRepeating(UpdateReputations, 0f, 0.05f)`.
const UPDATE_PERIOD: f64 = 0.05;

/// The `UpdateReputations` invoke when due, on `SendRelationships`' clock and phase (both start in
/// ServerInit; `contacts::frame`): at most once a frame, then on to the first grid point past `now`
/// (InvokeHandlerBase.DoTick's repeat).
pub fn reputation_frame(world: &mut World, now: f64, phase: Option<f64>) {
    let mut s = world.get_resource::<ManagerState>().cloned().unwrap_or_default();
    let due = *s.next_reputation.get_or_insert_with(|| match phase {
        Some(p) => p + ((now - p) / UPDATE_PERIOD).ceil() * UPDATE_PERIOD,
        None => 0.0,
    });
    if now >= due {
        s.next_reputation = Some(now + UPDATE_PERIOD - (now - due) % UPDATE_PERIOD);
    }
    world.insert_resource(s);
    if now >= due {
        update_reputations(world);
    }
}

/// port: BasePlayer.get_requestingReputationUpdate
#[crate::probe::hit]
pub fn requesting_reputation_update(world: &World, player: Entity) -> bool {
    world.get::<Reputation>(player).is_some_and(|r| r.requesting_update)
}

/// port: BasePlayer.set_requestingReputationUpdate
#[crate::probe::hit]
pub fn set_requesting_reputation_update(world: &mut World, player: Entity, value: bool) {
    let mut r = world.get::<Reputation>(player).copied().unwrap_or_default();
    r.requesting_update = value;
    world.entity_mut(player).insert(r);
}

/// port: RelationshipManager.maxTeamSize — `maxTeamSize_Internal` (the setter's network update
/// is the convar's).
#[crate::probe::hit]
pub fn max_team_size() -> i32 {
    crate::teams::MAX_TEAM_SIZE as i32
}

/// port: RelationshipManager.get_ServerInstance
#[crate::probe::hit]
pub fn server_instance(s: &ManagerState) -> Option<Entity> {
    s.server_instance
}

/// port: RelationshipManager.set_ServerInstance
#[crate::probe::hit]
pub fn set_server_instance(s: &mut ManagerState, e: Option<Entity>) {
    s.server_instance = e;
}

/// port: RelationshipManager.get_Database
#[crate::probe::hit]
pub fn database(s: &ManagerState) -> Option<&str> {
    s.database.as_deref()
}

/// port: RelationshipManager.set_Database
#[crate::probe::hit]
pub fn set_database(s: &mut ManagerState, db: Option<String>) {
    s.database = db;
}

/// port: RelationshipManager.OnEnable — the first manager is the instance; a second one logs
/// and is destroyed (returns false).
#[crate::probe::hit]
pub fn on_enable(s: &mut ManagerState, e: Entity) -> bool {
    if s.server_instance.is_some() {
        tracing::error!("Major fuckup! RelationshipManager spawned twice, Contact Developers!");
        return false;
    }
    s.server_instance = Some(e);
    true
}

/// port: RelationshipManager.InitShared — after base: (re)open `{rootFolder}/relationship.289.db`.
/// TODO(exact): `RelationshipManagerDB` (mugshot store) isn't modelled; only the path is kept.
#[crate::probe::hit]
pub fn init_shared(s: &mut ManagerState, root_folder: &str) {
    s.database = Some(format!("{root_folder}/relationship.{}.db", 289));
}

/// port: RelationshipManager.ServerInit — after base: with contacts on, `UpdateReputations` every
/// 0.05 s and `SendRelationships` every 5 s (both from 0). Returns the two repeat periods.
#[crate::probe::hit]
pub fn server_init() -> Option<(f32, f32)> {
    CONTACTS.then_some((0.05, 5.0))
}

/// port: RelationshipManager.GetAcquaintanceMaxDist — `seendistance`.
#[crate::probe::hit]
pub fn get_acquaintance_max_dist() -> f32 {
    super::contacts_seen::SEEN_DISTANCE
}

/// port: RelationshipManager.GetReputationFor — starting reputation, +1 per friend or
/// acquaintance over weight 60, −1 per enemy, over every owner's list (dictionary order).
#[crate::probe::hit]
pub fn get_reputation_for(c: &Contacts, starting: i32, player_id: u64) -> i32 {
    let mut n = starting;
    for owner in c.in_order() {
        let Some(r) = c.owners.get(&owner).and_then(|l| l.iter().find(|r| r.player == player_id)) else { continue };
        match r.kind {
            FRIEND => n += 1,
            kind::ACQUAINTANCE if r.weight > 60 => n += 1,
            kind::ENEMY => n -= 1,
            _ => {}
        }
    }
    n
}

/// `ListHashSet`: a new one goes last, the last one fills a removed one's place.
fn follow(active: &mut Vec<Entity>, online: &[Entity]) {
    while let Some(gone) = active.iter().position(|e| !online.contains(e)) {
        active.swap_remove(gone);
    }
    for &e in online {
        if !active.contains(&e) {
            active.push(e);
        }
    }
}

/// port: RelationshipManager.UpdateReputations — one active player per call, round robin: a
/// requested update recomputes its reputation (network update on a change).
/// TODO(exact): a replay starts at index 0, vanilla's window anywhere (tools/tap ReputationTap records it).
#[crate::probe::hit]
pub fn update_reputations(world: &mut World) {
    let online = crate::admin::active_players(world);
    let mut s = world.get_resource::<ManagerState>().cloned().unwrap_or_default();
    follow(&mut s.active, &online);
    let players = s.active.clone();
    if !CONTACTS || players.is_empty() {
        world.insert_resource(s);
        return;
    }
    if s.last_reputation_update_index >= players.len() {
        s.last_reputation_update_index = 0;
    }
    let p = players[s.last_reputation_update_index];
    if requesting_reputation_update(world, p) {
        let userid = world.get::<Player>(p).map_or(0, |pl| pl.userid);
        let rep = world.get_resource::<Contacts>().map_or(s.starting_reputation, |c| get_reputation_for(c, s.starting_reputation, userid));
        let mut r = world.get::<Reputation>(p).copied().unwrap_or_default();
        if r.value != rep {
            r.value = rep;
            world.entity_mut(p).insert(NetworkDirty);
        }
        r.requesting_update = false;
        world.entity_mut(p).insert(r);
    }
    s.last_reputation_update_index += 1;
    world.insert_resource(s);
}

/// port: RelationshipManager.GetNumberRelationships
#[crate::probe::hit]
pub fn get_number_relationships(c: &Contacts, player: u64) -> i32 {
    c.owners.get(&player).map_or(0, |l| l.len() as i32)
}

/// port: RelationshipManager.CleanupOldContacts — at the cap, forget `owner`'s contacts of that
/// type unseen for `forgetafterminutes` (each found online player re-requests its reputation);
/// true when there is now room. `realtime` = `realtimeSinceStartup`.
#[crate::probe::hit]
pub fn cleanup_old_contacts(world: &mut World, owner: u64, player_id: u64, relationship_type: i32, realtime: f32) -> bool {
    let n = world.get_resource::<Contacts>().map_or(0, |c| get_number_relationships(c, player_id));
    if n < MAX_PLAYER_RELATIONSHIPS {
        return true;
    }
    let stale: Vec<u64> = world.get_resource::<Contacts>().and_then(|c| c.owners.get(&owner)).map_or_else(Vec::new, |l| {
        l.iter().filter(|r| r.kind == relationship_type && realtime - r.last_seen > FORGET_AFTER_MINUTES as f32 * 60.0).map(|r| r.player).collect()
    });
    for &id in &stale {
        if let Some(p) = crate::admin::find_by_id(world, id) {
            set_requesting_reputation_update(world, p, true);
        }
    }
    for &id in &stale {
        super::mugshots::forget(world, owner, id);
    }
    n - (stale.len() as i32) < MAX_PLAYER_RELATIONSHIPS
}

/// port: RelationshipManager.GetRelationshipSaveByID — `playerID` and each relation's `ToProto`
/// (`GetRelationships` adds a missing owner, so never null).
#[crate::probe::hit]
pub fn get_relationship_save_by_id(c: &mut Contacts, player_id: u64, realtime: f32) -> RelationshipManagerPlayerRelationships {
    let relations = c.owner(player_id).iter().map(|r| r.to_proto(realtime)).collect();
    RelationshipManagerPlayerRelationships { player_id, relations }
}
