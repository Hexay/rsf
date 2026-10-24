//! The part of `PlayerMetabolism` the damage model drives: `bleeding` (added by bleed-causing
//! hits, drained as Bleeding damage every `server.metabolismtick`), `pending_health`, and
//! `SendChanges` (`UpdateMetabolism`). Calories, hydration, temperature and the rest stay at
//! their start values (`entity::save`), so a delta never carries them. TODO the full sim.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::PlayerMetabolism as ProtoMetabolism;

use super::convars::METABOLISM_TICK;
use super::damage;
use super::hit::HitInfo;
use crate::entity::network::subscribers_in_order;
use crate::entity::player::{Player, life};
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;
use crate::truth::StringPool;

/// `bleeding.max` / `pending_health.max` (the player prefab's PlayerMetabolism).
const BLEEDING_MAX: f32 = 100.0;
const PENDING_HEALTH_MAX: f32 = 100.0;

#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Metabolism {
    pub bleeding: f32,
    pub pending_health: f32,
    /// `isDirty` (set by `OnHealthChanged`).
    pub dirty: bool,
    pub needs_full_snapshot: bool,
    /// The values last sent (`MetabolismAttribute.lastValue` / `_lastSentHealth`).
    pub sent_bleeding: f32,
    pub sent_pending_health: f32,
    pub sent_health: f32,
    pub since_tick: f32,
}

fn metabolism(world: &mut World, e: Entity) -> Mut<'_, Metabolism> {
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(Metabolism::default());
    ent.into_mut::<Metabolism>()
        .unwrap_or_else(|| unreachable!("inserted if new"))
}

/// port: MetabolismAttribute.Add on `bleeding` (clamped to [min, max]).
pub fn add_bleeding(world: &mut World, e: Entity, amount: f32) {
    let mut m = metabolism(world, e);
    m.bleeding = (m.bleeding + amount).clamp(0.0, BLEEDING_MAX);
}

pub fn set_bleeding(world: &mut World, e: Entity, value: f32) {
    metabolism(world, e).bleeding = value;
}

/// port: MetabolismAttribute.Subtract on `pending_health`.
pub fn subtract_pending_health(world: &mut World, e: Entity, amount: f32) {
    let mut m = metabolism(world, e);
    m.pending_health = (m.pending_health - amount).clamp(0.0, PENDING_HEALTH_MAX);
}

/// port: PlayerMetabolism.Reset + MarkNeedsFullSnapshot (RespawnAt).
pub fn reset(world: &mut World, e: Entity) {
    *metabolism(world, e) = Metabolism {
        dirty: true,
        needs_full_snapshot: true,
        ..Default::default()
    };
}

/// port: PlayerMetabolism.Save — the start values `entity::save` sends, with ours on top.
pub fn save(world: &World, e: Entity) -> ProtoMetabolism {
    let m = world.get::<Metabolism>(e).cloned().unwrap_or_default();
    ProtoMetabolism {
        health: world.get::<Player>(e).map_or(0.0, |p| p.health),
        calories: 100.0,
        hydration: 100.0,
        heartrate: 0.5,
        temperature: 20.0,
        oxygen: 1.0,
        bleeding: m.bleeding,
        pending_health: m.pending_health,
        ..Default::default()
    }
}

/// port: PlayerMetabolism.SendChanges — a full `Save` when dirty, else the changed fields
/// (`GetChangedMask`: bleeding 0x100, pending_health 0x800, health 0x1000 when it moved more
/// than 0.01), as RPC `UpdateMetabolism` to the owner.
pub fn send_changes(world: &mut World, e: Entity) {
    let health = world.get::<Player>(e).map_or(0.0, |p| p.health);
    let full = save(world, e);
    let mut m = metabolism(world, e);
    let mut mask = 0u32;
    if m.bleeding != m.sent_bleeding {
        mask |= 0x100;
    }
    if m.pending_health != m.sent_pending_health {
        mask |= 0x800;
    }
    if (health - m.sent_health).abs() > 0.01 {
        mask |= 0x1000;
        m.sent_health = health;
    }
    m.sent_bleeding = m.bleeding;
    m.sent_pending_health = m.pending_health;
    let all = m.needs_full_snapshot || m.dirty;
    m.needs_full_snapshot = false;
    m.dirty = false;
    if !all && mask == 0 {
        return;
    }
    let msg = if all {
        full
    } else {
        ProtoMetabolism {
            changed_mask: mask,
            bleeding: if mask & 0x100 != 0 {
                full.bleeding
            } else {
                0.0
            },
            pending_health: if mask & 0x800 != 0 {
                full.pending_health
            } else {
                0.0
            },
            health: if mask & 0x1000 != 0 { health } else { 0.0 },
            ..Default::default()
        }
    };
    let (Some(conn), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("UpdateMetabolism");
    let args = msg.to_bytes().unwrap_or_default();
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// port: BaseMetabolism.ServerUpdate + PlayerMetabolism.ServerUpdate (Network schedule, the
/// per-player update) — only players already in the damage model (a `Metabolism` component):
/// every `metabolismtick` a living player's bleeding drains as Bleeding damage (`DoMetabolismDamage`,
/// 1/3 a second); `SendChanges` after a tick or when dirty, if connected.
pub fn server_update(world: &mut World) {
    let dt = crate::config::ServerConfig::network_period(world.resource()).as_secs_f32();
    for e in subscribers_in_order(world) {
        let Some(mut m) = world.get_mut::<Metabolism>(e) else {
            continue;
        };
        m.since_tick += dt;
        let ran = m.since_tick > METABOLISM_TICK;
        let delta = if ran {
            std::mem::take(&mut m.since_tick)
        } else {
            0.0
        };
        let (bleeding, pending) = (m.bleeding, m.dirty || m.needs_full_snapshot);
        let (alive, connected) = world.get::<Player>(e).map_or((false, false), |p| {
            (p.lifestate == life::ALIVE, p.owner.is_some())
        });
        if ran && alive && connected && bleeding > 0.0 {
            let amount = delta * (1.0 / 3.0);
            let at = world
                .get::<crate::entity::Transform>(e)
                .map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
            let zero = rsf_physics::Vec3::ZERO;
            let mut hit = HitInfo::new_damage(None, e, damage::BLEEDING, amount, at, zero);
            super::player::hurt(world, e, &mut hit);
            if let Some(mut m) = world.get_mut::<Metabolism>(e) {
                m.bleeding = (m.bleeding - amount).clamp(0.0, BLEEDING_MAX);
            }
        }
        if (ran || pending) && connected {
            send_changes(world, e);
        }
    }
}
