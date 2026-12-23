//! `BuildingPrivlidge` (the tool cupboard): its authorised list and the group-size upkeep
//! multiplier, `ServerInit`, the deployer's auto-authorisation and the delayed network update.

use bevy_ecs::prelude::*;

use super::auth_list::AuthList;
use super::convars::UpkeepConvars;
use crate::config::ServerConfig;
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
use crate::entity::net_cached::with_query;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Networkable};
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `BuildingPrivlidge` state.
#[derive(Component, Debug, Clone)]
pub struct Privilege {
    /// `authorizedPlayers`.
    pub authorized: AuthList,
    /// `recentGroupMembers`: userid → `Epoch.Current` when last counted.
    pub recent: Vec<(u64, u32)>,
    /// `cachedGroupUpkeepMultiplier`.
    pub group_multiplier: f32,
    /// `cachedGroupAuthCount`.
    pub group_auth_count: i32,
    /// `cachedProtectedMinutes` and when it is next recomputed (`nextProtectedCalcTime`).
    pub protected_minutes: f32,
    pub next_protected_calc: f32,
    /// The pending `DelayedUpdate` invoke.
    pub delayed_update_at: Option<f32>,
    /// `upkeepBuffer`: fractional upkeep owed per itemid, paid in whole items.
    pub upkeep_buffer: Vec<(i32, f32)>,
    /// The inventory as last seen (`OnInventoryDirty` / `OnItemAddedOrRemoved` detection).
    pub inventory_seen: Vec<(u64, i32, i32)>,
}

impl Default for Privilege {
    fn default() -> Self {
        Self {
            authorized: AuthList::default(),
            recent: Vec::new(),
            group_multiplier: 1.0,
            group_auth_count: 0,
            protected_minutes: 0.0,
            next_protected_calc: 0.0,
            delayed_update_at: None,
            upkeep_buffer: Vec::new(),
            inventory_seen: Vec::new(),
        }
    }
}

impl Privilege {
    /// port: BuildingPrivlidge.IsAuthed(ulong)
    #[crate::probe::hit]
    pub fn is_authed(&self, userid: u64) -> bool {
        self.authorized.contains(userid)
    }

    /// port: BuildingPrivlidge.AnyAuthed
    #[crate::probe::hit]
    pub fn any_authed(&self) -> bool {
        !self.authorized.is_empty()
    }
}

fn epoch(world: &World) -> u32 {
    crate::persist::epoch_now(world)
}

pub fn is_privilege_prefab(world: &World, prefab: u32) -> bool {
    world
        .resource::<Prefabs>()
        .get(prefab)
        .is_some_and(|p| p.is("BuildingPrivlidge"))
}

/// port: BuildingPrivlidge.ServerInit (+ Load of a saved record's `users`) —
/// `RecalculateGroupUpkeep`. Called by `lifecycle::server_init`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    if !is_privilege_prefab(world, prefab) {
        return;
    }
    let mut p = Privilege::default();
    if let Some(bp) = world
        .get::<Restored>(e)
        .and_then(|r| r.0.building_privilege.as_deref())
    {
        for u in &bp.users {
            p.authorized.add(u.userid);
        }
    }
    world.entity_mut(e).insert(p);
    recalculate_group_upkeep(world, e);
}

/// port: BuildingPrivlidge.CalculateGroupUpkeepMultiplier
#[crate::probe::hit]
pub fn group_upkeep_multiplier(cv: &UpkeepConvars, auth_count: i32) -> f32 {
    if !cv.group_scaling || auth_count <= 0 {
        return 1.0;
    }
    let mut left = auth_count;
    let mut sum = 0.0f32;
    for i in 0..3 {
        let cap = if i < 2 {
            cv.group_tier_count[i]
        } else {
            i32::MAX
        };
        if left <= 0 {
            break;
        }
        let n = left.min(cap.max(0));
        left -= n;
        sum += n as f32 * cv.group_tier_increase[i];
    }
    (1.0 + sum).min(cv.group_max_multiplier)
}

/// port: BuildingPrivlidge.RecalculateGroupUpkeep — `PruneGroupMembers` (+ trim to
/// `upkeep_group_history_max`); a changed count or multiplier queues the delayed update. Code
/// locks are not ported, so `RefreshDoorGroupMembers` counts nobody.
#[crate::probe::hit]
pub fn recalculate_group_upkeep(world: &mut World, e: Entity) {
    let now = epoch(world);
    let cv = world.resource::<ServerConfig>().upkeep.clone();
    let Some(mut p) = world.get_mut::<Privilege>(e) else {
        return;
    };
    let window = crate::math::cast::f32_i64((cv.group_window_hours * 3600.0).max(0.0));
    let authed = p.authorized.clone();
    p.recent.retain(|&(id, t)| {
        let age = now as i64 - t as i64;
        !authed.contains(id) && age < window && age >= 0
    });
    let max = cv.group_history_max.max(0) as usize;
    while p.recent.len() > max {
        let oldest = p
            .recent
            .iter()
            .enumerate()
            .min_by_key(|(_, (_, t))| *t)
            .map(|(i, _)| i);
        match oldest {
            Some(i) => {
                p.recent.remove(i);
            }
            None => break,
        }
    }
    let count = (p.authorized.len() + p.recent.len()) as i32;
    let mult = group_upkeep_multiplier(&cv, count);
    if count != p.group_auth_count || mult != p.group_multiplier {
        p.group_auth_count = count;
        p.group_multiplier = mult;
        add_delayed_update(world, e);
    }
}

pub const DELAYED_UPDATE: &str = "BuildingPrivlidge.DelayedUpdate";

/// port: BuildingPrivlidge.AddDelayedUpdate — (re)invoke `DelayedUpdate` in 1 s: on lockstep's
/// handler, else on ours' clock ([`run_delayed_updates`]).
#[crate::probe::hit]
pub fn add_delayed_update(world: &mut World, e: Entity) {
    if world.contains_resource::<InvokeHandler>() {
        return invoke_randomized(world, e, DELAYED_UPDATE, 1.0, -1.0, 0.0);
    }
    let at = world.resource::<SimTime>().seconds() + 1.0;
    if let Some(mut p) = world.get_mut::<Privilege>(e) {
        p.delayed_update_at = Some(at);
    }
}

/// port: BuildingManager.Building.Dirty — the dominating cupboard's `BuildingDirty`.
#[crate::probe::hit]
pub fn building_dirty(world: &mut World, building: u32) {
    if let Some(tc) = super::lookup::dominating(world, building) {
        add_delayed_update(world, tc);
    }
}

/// port: BuildingPrivlidge.DelayedUpdate — `MarkProtectedMinutesDirty` + `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn delayed_update(world: &mut World, e: Entity) {
    let now = crate::sim::realtime(world);
    if let Some(mut p) = world.get_mut::<Privilege>(e) {
        p.next_protected_calc = now;
    }
    world.entity_mut(e).insert(NetworkDirty);
}

/// The due `DelayedUpdate` invokes, and `OnInventoryDirty`/`OnItemAddedOrRemoved` of each
/// cupboard's inventory (a changed contents list queues one), by net id.
pub fn run_delayed_updates(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due = Vec::new();
    let mut dirty = Vec::new();
    type Q = (Entity, &'static Networkable, &'static mut Privilege, Option<&'static crate::loot::LootInventory>);
    with_query::<Q, (), _>(world, |q, world| {
        for (e, n, mut p, inv) in q.iter_mut(world) {
            let seen: Vec<(u64, i32, i32)> = inv.map_or_else(Vec::new, |i| {
                i.0.items
                    .iter()
                    .map(|it| (it.uid, it.position, it.amount))
                    .collect()
            });
            if seen != p.inventory_seen {
                p.inventory_seen = seen;
                dirty.push((n.id.0, e));
            }
            if p.delayed_update_at.is_some_and(|t| t <= now) {
                p.delayed_update_at = None;
                due.push((n.id.0, e));
            }
        }
    });
    due.sort_unstable();
    for (_, e) in due {
        delayed_update(world, e);
    }
    dirty.sort_unstable();
    for (_, e) in dirty {
        add_delayed_update(world, e);
    }
}

/// port: BuildingPrivlidge.AddPlayer — refused at max auth capacity (`Reserved5`, only set by
/// game modes that limit team auths: never here).
#[crate::probe::hit]
pub fn add_player(world: &mut World, e: Entity, userid: u64) {
    let Some(mut p) = world.get_mut::<Privilege>(e) else {
        return;
    };
    p.authorized.add(userid);
    p.recent.retain(|&(id, _)| id != userid);
    recalculate_group_upkeep(world, e);
}

/// port: BuildingPrivlidge.RemovePlayer — a removed player stays in the group window.
#[crate::probe::hit]
pub fn remove_player(world: &mut World, e: Entity, userid: u64) {
    let now = epoch(world);
    let Some(mut p) = world.get_mut::<Privilege>(e) else {
        return;
    };
    if !p.authorized.remove(userid) {
        return;
    }
    set_recent(&mut p.recent, userid, now);
    recalculate_group_upkeep(world, e);
}

/// port: BuildingPrivlidge.ClearAuthList
#[crate::probe::hit]
pub fn clear_auth_list(world: &mut World, e: Entity) {
    let now = epoch(world);
    let Some(mut p) = world.get_mut::<Privilege>(e) else {
        return;
    };
    let ids: Vec<u64> = p.authorized.iter().collect();
    for id in ids {
        set_recent(&mut p.recent, id, now);
    }
    p.authorized.clear();
    recalculate_group_upkeep(world, e);
}

fn set_recent(recent: &mut Vec<(u64, u32)>, id: u64, now: u32) {
    match recent.iter_mut().find(|(r, _)| *r == id) {
        Some(r) => r.1 = now,
        None => recent.push((id, now)),
    }
}

/// port: ItemModDeployable.OnDeployed — a deployed cupboard authorises its deployer (sent with
/// `AttachToBuilding`'s queued update, after the spawn snapshot).
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, e: Entity, userid: u64) {
    if world.get::<Privilege>(e).is_some() {
        add_player(world, e, userid);
    }
}
