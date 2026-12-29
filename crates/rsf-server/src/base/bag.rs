//! `SleepingBag` (bags and beds): the deployer assignment, the per-player bag lists
//! (`bagsPerPlayer`), the reuse timers (`SetBagTimer`, `unlockTime`, `secondsBetweenReuses`) and
//! the snapshot. RPCs: `bag_rpc`; respawning at one: `respawn`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SleepingBag as ProtoBag};

use super::flags::{self, RESERVED3};
use crate::clocks::reads;
use crate::entity::bounds::position;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;
use crate::entity::player::Player;
use crate::entity::{NetworkDirty, Networkable};
use crate::entity::save::SaveInfo;
use crate::truth::Prefabs;
use crate::truth::base_fields::BagFields;

/// `server.respawnresetrange` (convars.json default).
pub const RESPAWN_RESET_RANGE: f32 = 50.0;

/// One bag's state (`deployerUserID`, `unlockTime`, `niceName`, …).
#[derive(Component, Debug, Clone, PartialEq)]
#[component(on_remove = on_bag_removed)]
pub struct Bag {
    pub deployer: u64,
    pub unlock_time: f32,
    pub nice_name: String,
    pub show_on_compass: bool,
    pub favourite: bool,
    /// `playerCooldowns`, insertion order.
    pub player_cooldowns: Vec<(u64, f32)>,
    pub notify_on_init: bool,
}

/// `SleepingBag.sleepingBags` and `bagsPerPlayer` (list order is insertion order).
#[derive(Resource, Debug, Default)]
pub struct Bags {
    pub all: Vec<Entity>,
    pub per_player: HashMap<u64, Vec<Entity>>,
}

pub fn fields(world: &World, e: Entity) -> Option<BagFields> {
    let n = world.get::<Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.fields.base.bag.clone()
}

fn now(world: &World) -> f32 {
    crate::sim::realtime(world)
}

/// port: SleepingBag.EvaluatedSecondsBetweenReuses (a StaticRespawnArea's type is no other field's: no addition)
#[crate::probe::hit]
pub fn seconds_between_reuses(world: &World, f: &BagFields) -> f32 {
    let addition = match f.respawn_type {
        1 | 3 => crate::conn::convars::float(world, "server.respawntimeadditionbag", 0.0),
        2 | 4 => crate::conn::convars::float(world, "server.respawntimeadditionbed", 0.0),
        _ => 0.0,
    };
    f.seconds_between_reuses + addition
}

/// The player's bags (`FindForPlayer(id, ignoreTimers: true)`; no static respawn areas).
pub fn find_for_player(world: &World, userid: u64) -> Vec<Entity> {
    world
        .get_resource::<Bags>()
        .and_then(|b| b.per_player.get(&userid))
        .cloned()
        .unwrap_or_default()
}

/// port: SleepingBag.AddBagForPlayer (no relationship manager to update)
#[crate::probe::hit]
pub fn add_bag_for_player(world: &mut World, bag: Entity, user: u64) {
    if user == 0 {
        return;
    }
    let mut bags = world.get_resource_or_init::<Bags>();
    let list = bags.per_player.entry(user).or_default();
    if !list.contains(&bag) {
        list.push(bag);
    }
}

/// port: SleepingBag.RemoveBagForPlayer
#[crate::probe::hit]
pub fn remove_bag_for_player(world: &mut World, bag: Entity, user: u64) {
    let mut bags = world.get_resource_or_init::<Bags>();
    if let Some(list) = bags.per_player.get_mut(&user) {
        list.retain(|&b| b != bag);
        if list.is_empty() {
            bags.per_player.remove(&user);
        }
    }
}

/// port: SleepingBag.GetUnlockSeconds
#[crate::probe::hit]
pub fn unlock_seconds(world: &mut World, bag: Entity, userid: u64) -> f32 {
    let Some(b) = world.get::<Bag>(bag) else {
        return 0.0;
    };
    let unlock = b.unlock_time;
    let own = b.player_cooldowns.iter().find(|(u, _)| *u == userid).map(|c| c.1).filter(|&v| v > unlock);
    let mut clock = reads::call(world, reads::BAG_UNLOCK, userid);
    match own {
        Some(v) => (v - clock.read()).max(0.0),
        None if unlock < clock.read() => 0.0,
        None => unlock - clock.read(),
    }
}

/// port: SleepingBag.ValidForPlayer
#[crate::probe::hit]
pub fn valid_for_player(world: &World, bag: Entity, userid: u64, ignore_timers: bool) -> bool {
    world.get::<Bag>(bag).is_some_and(|b| {
        b.deployer == userid && (ignore_timers || b.unlock_time < now(world))
    })
}

/// `SleepingBagResetReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reset {
    Respawned,
    Placed,
}

/// port: SleepingBag.SetBagTimer — no game mode: a respawn within `respawnresetrange` restarts
/// the bag's reuse timer; a placement starts it (the neighbour scan reads the placed bag's own
/// `unlockTime`, as vanilla).
#[crate::probe::hit]
pub fn set_bag_timer(world: &mut World, bag: Entity, at: rsf_physics::Vec3, why: Reset, player: Entity) {
    let (Some(f), Some(pos)) = (fields(world, bag), position(world, bag)) else {
        return;
    };
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    let reuse = seconds_between_reuses(world, &f);
    if why == Reset::Respawned && crate::math::unity::distance_v(at, pos) <= RESPAWN_RESET_RANGE {
        let until = reads::call(world, reads::BAG_TIMER, user).read() + reuse;
        if let Some(mut b) = world.get_mut::<Bag>(bag) {
            if f.per_player_respawn_cooldown {
                match b.player_cooldowns.iter_mut().find(|(u, _)| *u == user) {
                    Some(c) => c.1 = c.1.max(until),
                    None => b.player_cooldowns.push((user, until)),
                }
            } else {
                b.unlock_time = until;
            }
        }
        world.entity_mut(bag).insert(NetworkDirty);
    }
    if why != Reset::Placed {
        return;
    }
    let deployer = world.get::<Bag>(bag).map_or(0, |b| b.deployer);
    let own = world.get::<Bag>(bag).map_or(0.0, |b| b.unlock_time);
    let mut clock = reads::call(world, reads::BAG_TIMER, user);
    let mut start = clock.read();
    let t = clock.read();
    if deployer != 0 {
        for other in find_for_player(world, deployer) {
            let near = position(world, other).is_some_and(|p| crate::math::unity::distance_v(p, at) <= RESPAWN_RESET_RANGE);
            let u = world.get::<Bag>(other).map_or(0.0, |b| b.unlock_time);
            if u >= t && u > start && near {
                start = own;
            }
        }
    }
    let until = clock.read() + reuse;
    if let Some(mut b) = world.get_mut::<Bag>(bag) {
        b.unlock_time = start.max(until);
    }
    world.entity_mut(bag).insert(NetworkDirty);
}

/// port: SleepingBag.OnPlaced → SetDeployedBy — the deployer, the placement timer, a
/// respawn-options notice once spawned.
#[crate::probe::hit]
pub fn on_placed(world: &mut World, bag: Entity, player: Entity) {
    let Some(f) = fields(world, bag) else {
        return;
    };
    let deployer = world.get::<Player>(player).map_or(0, |p| p.userid);
    world.entity_mut(bag).insert(Bag {
        deployer,
        unlock_time: 0.0,
        nice_name: f.nice_name,
        show_on_compass: false,
        favourite: false,
        player_cooldowns: Vec::new(),
        notify_on_init: true,
    });
    let at = position(world, bag).unwrap_or_default();
    let queued = world.get::<NetworkDirty>(bag).is_some();
    set_bag_timer(world, bag, at, Reset::Placed, player);
    // Before Spawn, SetDeployedBy's SendNetworkUpdate reaches nobody.
    if !queued {
        world.entity_mut(bag).remove::<NetworkDirty>();
    }
}

/// port: SleepingBag.ServerInit (+ Load of a saved record) — into `sleepingBags` and its
/// deployer's list; the deployer told (`NotifyPlayer`) after a placement.
#[crate::probe::hit]
pub fn server_init(world: &mut World, bag: Entity) {
    if fields(world, bag).is_none() {
        return;
    }
    if world.get::<Bag>(bag).is_none() {
        // only storage gets `Disk`; the network form keeps `sleepingBag` whole (`saved::network_form`)
        let saved = world
            .get::<crate::entity::saved::Disk>(bag)
            .and_then(|d| d.0.sleeping_bag.as_deref().cloned())
            .or_else(|| world.get::<crate::entity::saved::Restored>(bag).and_then(|r| r.0.sleeping_bag.as_deref().cloned()));
        super::bag_load::apply(world, bag, saved.as_ref());
    }
    let mut bags = world.get_resource_or_init::<Bags>();
    if bags.all.contains(&bag) {
        return;
    }
    bags.all.push(bag);
    let b = world.get::<Bag>(bag).cloned();
    if let Some(b) = b {
        add_bag_for_player(world, bag, b.deployer);
        if b.notify_on_init {
            if let Some(mut x) = world.get_mut::<Bag>(bag) {
                x.notify_on_init = false;
            }
            notify_player(world, b.deployer);
        }
    }
}

/// port: SleepingBag.NotifyPlayer — a connected player's `SendRespawnOptions`.
#[crate::probe::hit]
pub fn notify_player(world: &mut World, userid: u64) {
    if userid == 0 {
        return;
    }
    let p = world
        .query::<(Entity, &Player)>()
        .iter(world)
        .find(|(_, p)| p.userid == userid && p.owner.is_some())
        .map(|(e, _)| e);
    if let Some(p) = p {
        crate::entity::loading::send_respawn_options(world, p);
    }
}

pub const DELAYED_PLAYER_NOTIFY: &str = "SleepingBag.DelayedPlayerNotify";

/// port: SleepingBag.OnParentChanging — `Invoke(DelayedPlayerNotify, 0.1)`.
#[crate::probe::hit]
pub fn on_parent_changing(world: &mut World, bag: Entity) {
    if fields(world, bag).is_some() {
        invoke_lockstep::invoke_spawning(world, bag, Invoke::BagPlayerNotify, 0.1);
    }
}

/// A save's `Load(fromDisk)` of a bag with a parent: its SetParent.
pub fn loaded(world: &mut World, bag: Entity) {
    if world.get::<crate::entity::saved::Restored>(bag).is_some_and(|r| r.0.parent.is_some()) {
        on_parent_changing(world, bag);
    }
}

/// port: SleepingBag.DelayedPlayerNotify
#[crate::probe::hit]
pub fn delayed_player_notify(world: &mut World, bag: Entity) {
    if let Some(user) = world.get::<Bag>(bag).map(|b| b.deployer) {
        notify_player(world, user);
    }
}

/// port: SleepingBag.DoServerDestroy — out of the lists, the deployer told.
#[crate::probe::hit]
fn on_bag_removed(mut world: bevy_ecs::world::DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    let Some(user) = world.get::<Bag>(ctx.entity).map(|b| b.deployer) else {
        return;
    };
    let e = ctx.entity;
    world.commands().queue(move |w: &mut World| {
        w.get_resource_or_init::<Bags>().all.retain(|&b| b != e);
        remove_bag_for_player(w, e, user);
        notify_player(w, user);
    });
}

pub fn is_public(world: &World, bag: Entity) -> bool {
    flags::has(world, bag, RESERVED3)
}

/// port: SleepingBag.Save — disk: the name, `deployerID`, `showOnCompass`, `favourite`.
/// Network: the name, the viewer's `clientAssigned`, `isAssigned`, `showOnCompass` for the
/// deployer; the deployer's name and id for those `bag_teams::labelled`.
#[crate::probe::hit]
pub fn save(world: &World, bag: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(b) = world.get::<Bag>(bag) else {
        return;
    };
    if info.for_disk {
        msg.sleeping_bag = Some(Box::new(ProtoBag {
            name: Some(b.nice_name.clone()),
            deployer_id: b.deployer,
            show_on_compass: b.show_on_compass,
            favourite: b.favourite,
            // Gotcha: a pooled ProtoBuf.SleepingBag comes back with "" here, so vanilla writes it.
            team_member_name: Some(String::new()),
            ..Default::default()
        }));
        return;
    }
    let uid = super::viewer_userid(world, info.for_connection);
    let mine = b.deployer == uid;
    let labelled = super::bag_teams::labelled(world, b.deployer, uid);
    let name = world
        .iter_entities()
        .find_map(|e| e.get::<Player>().filter(|p| p.userid == b.deployer).map(|p| p.name.clone()))
        .unwrap_or_default();
    msg.sleeping_bag = Some(Box::new(ProtoBag {
        name: Some(b.nice_name.clone()),
        client_assigned: mine,
        is_assigned: b.deployer != 0,
        show_on_compass: b.show_on_compass && mine,
        team_member_name: Some(if labelled { name } else { String::new() }),
        team_member_id: if labelled { b.deployer } else { 0 },
        ..Default::default()
    }));
}
