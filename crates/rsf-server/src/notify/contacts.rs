//! `RelationshipManager`'s contacts: acquaintances made by seeing other players up close
//! (`contacts_seen`), each owner's list sent to its client (`CLIENT_RecieveLocalRelationships`)
//! by the manager's 5 s `SendRelationships` invoke when it changed. Teams, reputation updates,
//! mugshot uploads, notes and the contact RPCs are not ported.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{RelationshipManagerPlayerRelationshipInfo, RelationshipManagerPlayerRelationships};

use crate::entity::Networkable;
use crate::entity::player::{Player, flags};
use crate::sim::SimTime;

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
    /// `lastSeenTime`, sim seconds.
    pub last_seen: f32,
    pub last_mugshot: f32,
    pub awaiting_mugshot: bool,
}

#[derive(Resource, Debug, Default)]
pub struct Contacts {
    /// `relationships`: owner userid → its relations in insertion order (the dictionary's).
    owners: HashMap<u64, Vec<Relation>>,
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
    pub fn relation(&mut self, owner: u64, other: u64, name: Option<&str>) -> &mut Relation {
        let list = self.owners.entry(owner).or_default();
        let i = match list.iter().position(|r| r.player == other) {
            Some(i) => i,
            None => {
                list.push(Relation { player: other, ..Default::default() });
                list.len() - 1
            }
        };
        let r = &mut list[i];
        if let Some(n) = name {
            r.display_name = Some(n.to_owned());
        }
        r
    }

    /// port: RelationshipManager.MarkRelationshipsDirtyFor(BasePlayer)
    pub fn mark_dirty(&mut self, player: Entity) {
        if !self.dirty.contains(&player) {
            self.dirty.push(player);
        }
    }
}

/// port: RelationshipManager.Load — each saved owner's relations replace its list
/// (`lastSeenTime` = now − `timeSinceSeen`). Gotcha: a botfarm window's save carries the
/// acquaintances of earlier scenarios, most already at the weight cap — without them every
/// nearby bot pair starts over and is re-sent every 5 s.
pub fn load(world: &mut World, saved: &rsf_proto::generated::protobuf::RelationshipManager) {
    let now = world.resource::<SimTime>().seconds();
    let mut c = world.get_resource_or_insert_with(Contacts::default);
    for owner in &saved.relationships {
        let list = owner
            .relations
            .iter()
            .map(|r| Relation {
                player: r.player_id,
                display_name: r.display_name.clone(),
                kind: r.r#type,
                weight: r.weight,
                mugshot_crc: r.mugshot_crc,
                last_seen: now - r.time_since_seen,
                ..Default::default()
            })
            .collect();
        c.owners.insert(owner.player_id, list);
    }
}

/// port: BasePlayer.OnDied's contacts part — a player killed by another: both `SetSeen`, then
/// the killer becomes the victim's enemy (`SetRelationship(…, Enemy)`, weight 1).
pub fn killed_by(world: &mut World, victim: Entity, killer: Entity) {
    let ids = |w: &World, e: Entity| w.get::<Player>(e).map(|p| p.userid);
    let (Some(v), Some(k)) = (ids(world, victim), ids(world, killer)) else {
        return;
    };
    let now = world.resource::<SimTime>().seconds();
    let mut c = world.get_resource_or_insert_with(Contacts::default);
    for (owner, other) in [(k, v), (v, k)] {
        let r = c.relation(owner, other, None);
        if r.kind != kind::NONE {
            r.last_seen = now;
        }
    }
    super::contacts_seen::set_relationship(world, victim, killer, kind::ENEMY, 1);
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
    if !world.contains_resource::<Contacts>() {
        world.insert_resource(Contacts::default());
    }
    super::contacts_seen::update_queue(world);
    let phase = world.get_resource::<crate::gather::pins::SpawnPins>().and_then(|p| p.contacts_phase);
    let now = match phase {
        Some(_) => match crate::populate::pinned::clock(world) {
            Some(c) => c,
            None => return,
        },
        None => f64::from(world.resource::<SimTime>().seconds()),
    };
    let mut c = world.resource_mut::<Contacts>();
    let next = *c.next_send.get_or_insert_with(|| match phase {
        Some(p) => p + ((now - p) / SEND_PERIOD).ceil() * SEND_PERIOD,
        None => 0.0,
    });
    if now < next {
        return;
    }
    c.next_send = Some(next + SEND_PERIOD);
    send_relationships(world);
}

/// port: RelationshipManager.SendRelationships — every dirty player still connected and awake.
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
pub fn send_relationships_for(world: &mut World, player: Entity) {
    let (Some(userid), Some(rm)) = (world.get::<Player>(player).map(|p| p.userid), manager(world)) else {
        return;
    };
    let now = world.resource::<SimTime>().seconds();
    let mut c = world.resource_mut::<Contacts>();
    let msg = relationships_proto(userid, c.owners.entry(userid).or_default(), now);
    match msg.to_bytes() {
        Ok(args) => super::rpc_to_player(world, rm, player, "CLIENT_RecieveLocalRelationships", args),
        Err(e) => tracing::error!("encoding PlayerRelationships: {e}"),
    }
}

/// port: RelationshipManager.GetRelationshipSaveByID
fn relationships_proto(userid: u64, list: &[Relation], now: f32) -> RelationshipManagerPlayerRelationships {
    let relations = list
        .iter()
        .map(|r| RelationshipManagerPlayerRelationshipInfo {
            player_id: r.player,
            r#type: r.kind,
            weight: r.weight,
            mugshot_crc: r.mugshot_crc,
            display_name: r.display_name.clone(),
            notes: Some(String::new()),
            time_since_seen: now - r.last_seen,
        })
        .collect();
    RelationshipManagerPlayerRelationships { player_id: userid, relations }
}

/// port: RelationshipManager.Save's relationships (forDisk), owners in userid order.
pub fn save_relationships(world: &World) -> Vec<RelationshipManagerPlayerRelationships> {
    let Some(c) = world.get_resource::<Contacts>() else {
        return Vec::new();
    };
    let now = world.resource::<SimTime>().seconds();
    let mut owners: Vec<_> = c.owners.iter().collect();
    owners.sort_unstable_by_key(|(u, _)| **u);
    owners.into_iter().map(|(&u, list)| relationships_proto(u, list, now)).collect()
}
