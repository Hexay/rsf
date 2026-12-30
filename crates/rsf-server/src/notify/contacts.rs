//! `RelationshipManager`'s contacts: acquaintances made by seeing other players up close
//! (`contacts_seen`), each owner's list sent to its client (`CLIENT_RecieveLocalRelationships`)
//! by the manager's 5 s `SendRelationships` invoke when it changed, the contact RPCs
//! (`contacts_rpc`), and the `UpdateReputations` invoke (`relationship_port`). Teams: `crate::teams`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{RelationshipManagerPlayerRelationshipInfo, RelationshipManagerPlayerRelationships};

use super::contacts_list::Relations;
use crate::entity::Networkable;
use crate::entity::player::{Player, flags};

/// `StringPool.Get("assets/bundled/prefabs/system/server/relationship_manager.prefab")`.
pub const RELATIONSHIP_MANAGER_PREFAB: u32 = 827_927_784;
/// `InvokeRepeating(SendRelationships, 0f, 5f)`.
const SEND_PERIOD: f64 = 5.0;

/// `RelationshipManager.RelationshipType`.
pub mod kind {
    pub const NONE: i32 = 0;
    pub const ACQUAINTANCE: i32 = 1;
    pub const ENEMY: i32 = 3;
}

/// `PlayerRelationshipInfo`.
#[derive(Debug, Clone, Default)]
pub struct Relation {
    pub player: u64,
    pub display_name: Option<String>,
    pub kind: i32,
    pub weight: i32,
    pub mugshot_crc: u32,
    /// `""` for a new relation.
    pub notes: Option<String>,
    /// `lastSeenTime`, realtime seconds (`sim::real_time` at `determinism::start::time`).
    pub last_seen: f32,
    /// `lastMugshotTime`, realtime seconds as `last_seen`.
    pub last_mugshot: f32,
    pub awaiting_mugshot: bool,
}

impl Relation {
    /// port: RelationshipManager.PlayerRelationshipInfo.ToProto() — `realtime` = `realtimeSinceStartup`.
    #[crate::probe::hit]
    pub fn to_proto(&self, realtime: f32) -> RelationshipManagerPlayerRelationshipInfo {
        RelationshipManagerPlayerRelationshipInfo {
            player_id: self.player,
            r#type: self.kind,
            weight: self.weight,
            mugshot_crc: self.mugshot_crc,
            display_name: self.display_name.clone(),
            notes: Some(self.notes.clone().unwrap_or_default()),
            time_since_seen: realtime - self.last_seen,
        }
    }
}

#[derive(Resource, Debug, Default)]
pub struct Contacts {
    /// `relationships`: owner userid → its relations.
    pub(super) owners: HashMap<u64, Relations>,
    /// The dictionary's slots, the freed ones reused last first.
    order: Vec<Option<u64>>,
    free: Vec<usize>,
    /// `_dirtyRelationshipPlayers`.
    dirty: Vec<Entity>,
    /// `BasePlayer.lastAcquaintanceUpdate` start, sim seconds; absent = never (runs at once).
    pub(super) last_update: HashMap<Entity, f32>,
    /// Next `SendRelationships`, on the pins' clock when pinned, else sim seconds.
    next_send: Option<f64>,
}

impl Contacts {
    /// port: PlayerRelationships.GetRelations — the entry for `other`, added when missing, with
    /// the online player's current name.
    #[crate::probe::hit]
    pub fn relation(&mut self, owner: u64, other: u64, name: Option<&str>) -> &mut Relation {
        let list = self.owner(owner);
        let r = list.get_or_add(other);
        if let Some(n) = name {
            r.display_name = Some(n.to_owned());
        }
        r
    }

    /// Its mugshot stays stored: [`super::mugshots::forget`] removes both.
    pub(super) fn remove(&mut self, owner: u64, other: u64) -> Option<Relation> {
        self.owners.get_mut(&owner)?.remove(other)
    }

    /// port: RelationshipManager.HasRelations
    #[crate::probe::hit]
    pub fn has_relations(&self, owner: u64, other: u64) -> bool {
        self.owners.get(&owner).is_some_and(|l| l.contains(other))
    }

    /// port: RelationshipManager.GetRelationships — `relationships[owner]`, added (last in key
    /// order) when missing.
    #[crate::probe::hit]
    pub(super) fn owner(&mut self, owner: u64) -> &mut Relations {
        if !self.owners.contains_key(&owner) {
            match self.free.pop() {
                Some(slot) => self.order[slot] = Some(owner),
                None => self.order.push(Some(owner)),
            }
        }
        self.owners.entry(owner).or_default()
    }

    /// The owners in the dictionary's order.
    pub(super) fn in_order(&self) -> impl Iterator<Item = u64> + '_ {
        self.order.iter().flatten().copied()
    }

    /// `relationships.Remove(owner)`: whether there was a list.
    pub(super) fn remove_owner(&mut self, owner: u64) -> bool {
        let Some(slot) = self.order.iter().position(|&o| o == Some(owner)) else { return false };
        self.order[slot] = None;
        self.free.push(slot);
        self.owners.remove(&owner).is_some()
    }

    /// `relationships.Clear()`
    pub(super) fn clear_owners(&mut self) {
        self.owners.clear();
        self.order.clear();
        self.free.clear();
    }

    /// port: RelationshipManager.MarkRelationshipsDirtyFor(BasePlayer)
    #[crate::probe::hit]
    pub fn mark_dirty(&mut self, player: Entity) {
        if !self.dirty.contains(&player) {
            self.dirty.push(player);
        }
    }
}

/// port: RelationshipManager.Load — each saved owner's relations replace its list
/// (`lastSeenTime` = now − `timeSinceSeen`, now = the realtime vanilla's save of manager `id`
/// read for it, `contacts_clock`, else when it serialized the manager, `save_clock`). Gotcha: a
/// botfarm window's save carries the
/// acquaintances of earlier scenarios, most already at the weight cap — without them every
/// nearby bot pair starts over and is re-sent every 5 s.
#[crate::probe::hit]
pub fn load(world: &mut World, id: u64, saved: &rsf_proto::generated::protobuf::RelationshipManager) {
    let time = crate::determinism::start::time(world);
    let now = crate::clocks::save_clock::save_realtime(world, id, time).unwrap_or_else(|| crate::sim::real_time(world, time));
    let n = saved.relationships.iter().map(|o| o.relations.len()).sum();
    let mut reads = super::contacts_clock::save_reads(world, id, time, n).unwrap_or_default().into_iter();
    let mut c = world.get_resource_or_insert_with(Contacts::default);
    for owner in &saved.relationships {
        let list = owner
            .relations
            .iter()
            .map(|r| (r, reads.next().unwrap_or(now)))
            .map(|(r, now)| Relation {
                player: r.player_id,
                display_name: r.display_name.clone(),
                kind: r.r#type,
                weight: r.weight,
                mugshot_crc: r.mugshot_crc,
                notes: r.notes.clone(),
                last_seen: now - r.time_since_seen,
                ..Default::default()
            })
            .collect();
        *c.owner(owner.player_id) = list;
    }
}

/// port: BasePlayer.OnDied's contacts part — a player killed by a player (itself too): both `SetSeen`, then
/// the killer becomes the victim's enemy (`SetRelationship(…, Enemy)`, weight 1).
#[crate::probe::hit]
pub fn killed_by(world: &mut World, victim: Entity, killer: Entity) {
    let ids = |w: &World, e: Entity| w.get::<Player>(e).map(|p| p.userid);
    let (Some(v), Some(k)) = (ids(world, victim), ids(world, killer)) else {
        return;
    };
    set_seen(world, k, v);
    set_seen(world, v, k);
    super::contacts_seen::set_relationship(world, victim, killer, kind::ENEMY, 1, false);
}

/// port: RelationshipManager.SetSeen — `owner`'s entry for `other` (added when missing) takes the
/// realtime unless its type is None.
#[crate::probe::hit]
pub fn set_seen(world: &mut World, owner: u64, other: u64) {
    let time = crate::determinism::start::time(world);
    let seen = super::contacts_clock::take_set_seen(world, owner, other, time).unwrap_or_else(|| crate::sim::real_time(world, time));
    let r = get_relations(world, owner, other);
    if r.kind != kind::NONE {
        world.resource_mut::<Contacts>().relation(owner, other, None).last_seen = seen;
    }
}

/// port: PlayerRelationships.GetRelations with its `FindByID` (awake or sleeping) — `owner`'s
/// entry for `other`, added when missing, named after the player found; a copy.
#[crate::probe::hit]
pub fn get_relations(world: &mut World, owner: u64, other: u64) -> Relation {
    let name = crate::teams::find_player(world, other).and_then(|e| world.get::<Player>(e)).map(|p| p.name.clone());
    world.get_resource_or_insert_with(Contacts::default).relation(owner, other, name.as_deref()).clone()
}

/// The manager entity (restored from the save; vanilla creates it with the server).
pub(crate) fn manager(world: &mut World) -> Option<Entity> {
    world
        .query::<(Entity, &Networkable)>()
        .iter(world)
        .find(|(_, n)| n.prefab_id == RELATIONSHIP_MANAGER_PREFAB)
        .map(|(e, _)| e)
}

/// The per-frame work: `BasePlayer.RelationshipUpdateQueue` (ServerMgr.Update), then the
/// `SendRelationships` invoke when due. The invoke's phase is vanilla server's start time;
/// replays pin it (`rsf.pins` `contacts_phase`).
pub fn frame(world: &mut World) {
    super::contacts_seen::update_queue(world);
    if on_handler(world) {
        return;
    }
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    let phase = pins.and_then(|p| p.contacts_phase);
    let sends = pins.map(|p| p.notify.contacts_sends.clone()).unwrap_or_default();
    let now = match phase {
        Some(_) => match crate::populate::pinned::clock(world) {
            Some(c) => c,
            None => return,
        },
        None => f64::from(crate::determinism::start::time(world)),
    };
    super::relationship_port::reputation_frame(world, now, phase);
    let mut c = world.resource_mut::<Contacts>();
    let next = *c.next_send.get_or_insert_with(|| match phase {
        Some(p) => p + ((now - p) / SEND_PERIOD).ceil() * SEND_PERIOD,
        None => 0.0,
    });
    let due = pinned_run(&sends, next).unwrap_or(next);
    if now < due {
        return;
    }
    c.next_send = Some(due + SEND_PERIOD);
    send_relationships(world);
}

/// The recorded run that is this one (`SEND_REACH` around `next`): the invoke's game clock falls
/// behind on server hitches, so vanilla's runs drift late from the 5 s grid.
fn pinned_run(sends: &[f64], next: f64) -> Option<f64> {
    sends.iter().copied().filter(|&t| t >= next - SEND_REACH.0 && t <= next + SEND_REACH.1).min_by(|a, b| (a - next).abs().total_cmp(&(b - next).abs()))
}

/// How far before / after its nominal time a recorded run may be.
const SEND_REACH: (f64, f64) = (0.5, 2.5);

pub const UPDATE_REPUTATIONS: &str = "RelationshipManager.UpdateReputations";
pub const SEND_RELATIONSHIPS: &str = "RelationshipManager.SendRelationships";

/// port: RelationshipManager.ServerInit — with contacts on, `InvokeRepeating(UpdateReputations,
/// 0, 0.05)` and `InvokeRepeating(SendRelationships, 0, 5)` (lockstep's handler; else [`frame`]).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if super::relationship_port::CONTACTS && on_handler(world) && world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == RELATIONSHIP_MANAGER_PREFAB) {
        crate::entity::invoke_handler::invoke_randomized(world, e, UPDATE_REPUTATIONS, 0.0, 0.05, 0.0);
        crate::entity::invoke_handler::invoke_randomized(world, e, SEND_RELATIONSHIPS, 0.0, SEND_PERIOD as f32, 0.0);
    }
}

/// Whether lockstep's handler runs both invokes; free-clock worlds have a handler too.
fn on_handler(world: &World) -> bool {
    crate::determinism::lockstep_on(world) && world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>()
}

/// An invoke [`server_init`] registered, run by lockstep's handler.
pub fn run_method(world: &mut World, method: &str) -> bool {
    match method {
        UPDATE_REPUTATIONS => super::relationship_port::update_reputations(world),
        SEND_RELATIONSHIPS => {
            if !world.contains_resource::<Contacts>() {
                world.insert_resource(Contacts::default());
            }
            send_relationships(world);
        }
        _ => return false,
    }
    true
}

/// port: RelationshipManager.SendRelationships — every dirty player still connected and awake.
#[crate::probe::hit]
fn send_relationships(world: &mut World) {
    let dirty = std::mem::take(&mut world.resource_mut::<Contacts>().dirty);
    for p in dirty {
        let ok = world.get::<Player>(p).is_some_and(|pl| pl.owner.is_some() && !pl.has(flags::SLEEPING));
        if ok {
            send_relationships_for(world, p);
        }
    }
}

/// port: RelationshipManager.SendRelationshipsFor (GetRelationshipSaveByID → ToProto)
#[crate::probe::hit]
pub fn send_relationships_for(world: &mut World, player: Entity) {
    let (Some(userid), Some(rm)) = (world.get::<Player>(player).map(|p| p.userid), manager(world)) else {
        return;
    };
    let time = crate::determinism::start::time(world);
    let now = crate::sim::real_time(world, time);
    let n = world.resource_mut::<Contacts>().owner(userid).len();
    let mut reads = super::contacts_clock::take_send_reads(world, userid, time, n).unwrap_or_default().into_iter();
    let mut c = world.resource_mut::<Contacts>();
    let relations = c.owner(userid).iter().map(|r| r.to_proto(reads.next().unwrap_or(now))).collect();
    let msg = RelationshipManagerPlayerRelationships { player_id: userid, relations };
    match msg.to_bytes() {
        Ok(args) => super::rpc_to_player(world, rm, player, "CLIENT_RecieveLocalRelationships", args),
        Err(e) => tracing::error!("encoding PlayerRelationships: {e}"),
    }
}
