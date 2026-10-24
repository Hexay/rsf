//! `BaseCombatEntity` damage for the non-player combat entities M2 simulates (loot containers,
//! ore hotspots): `OnAttacked` → `DoHitNotify` → `Hurt` → `Die`. What dies does is the caller's
//! (`OnDied` differs per type).

use bevy_ecs::prelude::*;

use super::damage;
use super::hit::HitInfo;
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group};
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Networkable};
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::{Prefabs, Protections, StringPool};

/// `server.meleedamage` (also arrow/bullet/bleeding damage scales: 1).
const MELEE_DAMAGE: f32 = 1.0;

/// `BaseCombatEntity.health` / `lifestate`, mirrored into the network form's `baseCombat`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Combat {
    pub health: f32,
    pub dead: bool,
    /// `lastNotifyFrame`.
    pub last_notify_frame: u64,
}

/// `BaseCombatEntity.lastAttackedTime` (sim seconds; absent = `NegativeInfinity`), set by
/// `SetJustAttacked` on every attack.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct LastAttacked(pub f32);

/// port: BaseCombatEntity.SecondsSinceAttacked
pub fn seconds_since_attacked(world: &World, e: Entity) -> f32 {
    world.get::<LastAttacked>(e).map_or(f32::INFINITY, |a| {
        world.resource::<SimTime>().seconds() - a.0
    })
}

/// `health = value` with the network form's mirror (`baseCombat.health`).
pub fn set_health(world: &mut World, e: Entity, health: f32) {
    if let Some(mut c) = world.get_mut::<Combat>(e) {
        c.health = health;
    }
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(bc) = r.0.base_combat.as_mut()
    {
        bc.health = health;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Alive,
    Died,
}

/// port: BaseCombatEntity.Load + PostServerLoad — the saved health (clamped to the max), or
/// `startHealth` for a new entity.
pub fn server_init(world: &mut World, e: Entity) {
    let Some(start) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .filter(|p| p.is("BaseCombatEntity") && !p.is("BasePlayer"))
        .and_then(|p| p.start_health)
    else {
        return;
    };
    let saved = world
        .get::<Restored>(e)
        .and_then(|r| r.0.base_combat.as_deref())
        .map(|c| (c.health, c.state != 0));
    let (health, dead) = saved.unwrap_or((start, false));
    let health = if health.is_nan() || health > start {
        start
    } else {
        health
    };
    world.entity_mut(e).insert(Combat {
        health,
        dead,
        last_notify_frame: 0,
    });
}

/// port: BaseCombatEntity.OnAttacked — `DoHitNotify` while alive, then `Hurt`.
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) -> Outcome {
    if world.get::<Combat>(e).is_some_and(|c| !c.dead) {
        do_hit_notify(world, e, info);
    }
    hurt(world, e, info)
}

/// port: BaseCombatEntity.DoHitNotify — `HitNotify(predicted)` to the attacking player, once a
/// frame, melee only with `sendsMeleeHitNotification` (no spectators yet).
fn do_hit_notify(world: &mut World, e: Entity, info: &HitInfo) {
    let fields = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map(|p| {
            let s = p.fields.storage.clone().unwrap_or_default();
            (s.sends_hit_notification, s.sends_melee_hit_notification)
        });
    let (Some((sends, melee)), Some(player)) = (fields, info.initiator) else {
        return;
    };
    let frame = world.resource::<SimTime>().frame;
    let Some(mut c) = world.get_mut::<Combat>(e) else {
        return;
    };
    if !sends || player == e || frame == c.last_notify_frame {
        return;
    }
    c.last_notify_frame = frame;
    // Every hit here is a melee weapon's.
    if !melee {
        return;
    }
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("HitNotify");
    client_rpc(
        &mut world.resource_mut::<Outbox>(),
        conn,
        id,
        name,
        vec![u8::from(info.source != 0)],
    );
}

/// port: BaseCombatEntity.Hurt — protection (`baseProtection`), melee damage scale, no
/// Fun_Water on non-players; health networked; `Client_SetJustAttacked` to the group.
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> Outcome {
    let Some(c) = world.get::<Combat>(e).copied().filter(|c| !c.dead) else {
        return Outcome::Alive;
    };
    let protection = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| {
            p.fields
                .storage
                .as_ref()
                .and_then(|s| s.base_protection.clone())
        })
        .and_then(|n| world.resource::<Protections>().get(&n).copied());
    if let (true, Some(p)) = (info.use_protection, protection) {
        p.scale(&mut info.damage_types.0);
    }
    for t in [damage::SLASH, damage::BLUNT, damage::STAB] {
        info.damage_types.0[t] *= MELEE_DAMAGE;
    }
    info.damage_types.0[damage::FUN_WATER] = 0.0;
    let total = info.damage_types.total();
    let health = c.health - total;
    let died = health <= 0.0;
    world.entity_mut(e).insert(Combat {
        health: if died { 0.0 } else { health },
        dead: died,
        ..c
    });
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(bc) = r.0.base_combat.as_mut()
    {
        bc.health = if died { 0.0 } else { health };
        bc.state = i32::from(died);
    }
    let now = world.resource::<SimTime>().seconds();
    world.entity_mut(e).insert(NetworkDirty);
    let majority = info.damage_types.majority();
    if majority != 19 && majority != 23 {
        world.entity_mut(e).insert(LastAttacked(now));
        let name = world.resource::<StringPool>().get("Client_SetJustAttacked");
        rpc_to_group(world, e, name, Vec::new());
    }
    if died { Outcome::Died } else { Outcome::Alive }
}
