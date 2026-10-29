//! Movement AntiHack (rsf-antihack, docs/antihack/ANTIHACK.md) in the tick path: a tick's
//! position joins the player's tick path (`UpdatePositionFromTick`), and every frame the path is
//! finalized (`ServerFinalizePlayers`): a valid move becomes the server position, a rejected one
//! forces the client back. Violation levels over `antihack.maxviolation` kick.

use bevy_ecs::prelude::*;
use rsf_antihack::env::model_flags;
use rsf_antihack::{
    AntiHackState, Config, ForceRpc, MoveContext, PositionChange, Receipt, Subject,
    TickInput, terrain_due,
};
use rsf_proto::generated::global::PlayerTick;

use super::network::{GROUP_UPDATE_DELAY, PendingGroupUpdate};
use super::player::{Player, flags, life};
use super::{Networkable, PositionDirty, Transform, colliders, rpc, tick_history};
use crate::net::{ConnId, Outbox};
use crate::physics::Physics;
use crate::sim::SimTime;

pub const FORCE_POSITION_TO: u32 = 3_278_437_942;
pub const FORCE_POSITION_TO_PARENT_OFFSET: u32 = 616_869_704;

#[derive(Resource, Debug, Clone, Default)]
pub struct AntiHackConfig(pub Config);

#[derive(Component, Debug, Clone)]
pub struct AntiHack {
    pub state: AntiHackState,
    /// `modelState.flags` as the last finalize left them (`CheckModelState`): what a received
    /// tick's `ShouldIgnore` reads, while `Player::model_state` is already the tick's.
    pub model_flags: i32,
}

/// Kicks the entity layer asks for; the connection layer carries them out this frame.
#[derive(Resource, Debug, Default)]
pub struct PendingKicks(pub Vec<(ConnId, String)>);

/// port: BasePlayer.PlayerInit's AddToPlayerCache (AntiHack.OnPlayerAddedToCache) and
/// `TickCache.Reset` — a fresh state where the player stands, once per connection.
pub fn reset(world: &mut World, e: Entity) {
    let (Some(pos), Some(model_flags)) = (
        world.get::<Transform>(e).map(|t| t.position),
        world.get::<Player>(e).map(|p| p.model_state.flags),
    ) else {
        return;
    };
    world.entity_mut(e).insert(AntiHack {
        state: AntiHackState::new(pos.into()),
        model_flags,
    });
}

/// port: BasePlayer.RespawnAt's `TickCache.Reset(position)`: only the tick path restarts; the
/// AntiHack states (violations, `LastAdminCheatTime`, flyhack) carry over within a connection.
pub fn respawn(world: &mut World, e: Entity) {
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
        return;
    };
    match world.get_mut::<AntiHack>(e) {
        Some(mut ah) => ah.state.teleport(pos.into()),
        None => reset(world, e),
    }
}

/// `AntiHack.ShouldIgnore`'s view of the player, with `modelState.flags` = `model_flags`.
fn subject(p: &Player, model_flags: i32) -> Subject {
    Subject {
        flying: model_flags & model_flags::FLYING != 0,
        admin: p.has(flags::IS_ADMIN),
        developer: p.has(flags::IS_DEVELOPER),
        spectating: p.has(flags::SPECTATING),
        invisible: false,
    }
}

fn kick(world: &mut World, e: Entity, reason: &str) {
    if let Some(conn) = world.get::<Player>(e).and_then(|p| p.owner) {
        world
            .get_resource_or_init::<PendingKicks>()
            .0
            .push((conn, reason.to_owned()));
    }
}

fn force(world: &mut World, e: Entity, which: ForceRpc, pos: rsf_physics::Vec3) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let mut args = rpc::vector_arg(pos.into());
    let name = match which {
        ForceRpc::PositionTo => FORCE_POSITION_TO,
        ForceRpc::PositionToParentOffset => {
            args.extend(0u64.to_le_bytes());
            FORCE_POSITION_TO_PARENT_OFFSET
        }
    };
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// port: BasePlayer.UpdatePositionFromTick — the tick's position into the AntiHack tick path.
/// No parents or mount entities yet: a tick whose model state (finalized or its own) says
/// mounted is dropped, as vanilla drops a mounted player's.
pub fn receive_tick(world: &mut World, e: Entity, tick: &PlayerTick, now: f32) {
    let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
    let Some((who, mounted)) = world
        .get::<AntiHack>(e)
        .zip(world.get::<Player>(e))
        .map(|(ah, p)| {
            let flags = ah.model_flags | p.model_state.flags;
            (subject(p, ah.model_flags), flags & model_flags::MOUNTED != 0)
        })
    else {
        return;
    };
    let input = TickInput {
        position: rsf_physics::v3(tick.position.x, tick.position.y, tick.position.z),
        eye_pos: rsf_physics::v3(tick.eye_pos.x, tick.eye_pos.y, tick.eye_pos.z),
        parent_matches: tick.parent_id.0 == 0,
        mounted,
        stalled: false,
        has_parent: false,
        who,
    };
    let Some(mut ah) = world.get_mut::<AntiHack>(e) else {
        return;
    };
    let receipt = ah.state.receive_tick(&cfg, &input, now);
    if std::env::var_os("RSF_AHTRACE").is_some() {
        let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
        tracing::debug!(target: "rsf_server::validate", "AHTRACE tick {:?} {receipt:?} [player {id}]", input.position);
    }
    match receipt {
        Receipt::Added | Receipt::Dropped => {}
        Receipt::Rejected { force_to, too_far } => {
            let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
            tracing::debug!(
                target: "rsf_server::validate",
                "AntiHack tick rejected (too_far {too_far}): forced to {force_to:?} [player {id}]"
            );
            force(world, e, ForceRpc::PositionToParentOffset, force_to)
        }
        Receipt::Kick(reason) => {
            tracing::debug!(target: "rsf_server::validate", "AntiHack kick: {reason}");
            kick(world, e, reason)
        }
    }
}

/// port: BasePlayer.ServerFinalizePlayers + AntiHack.ValidateAgainstTerrain + EnforceViolations,
/// every frame (Inbound) in net id order: the finalize for alive, awake, loaded players; the
/// terrain check (skipping `ShouldIgnore` players) and enforcement for every connected one —
/// that `ShouldIgnore` is what first stamps an admin's `LastAdminCheatTime`, during the join.
pub fn antihack_frame(world: &mut World) {
    let time = *world.resource::<SimTime>();
    let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
    let phys = world.resource::<Physics>().clone();
    let game = phys.game();
    let env = super::antihack_env::ServerEnv::snapshot(world);
    let mut players: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable, &AntiHack)>()
        .iter(world)
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    players.sort_unstable();
    for (id, e) in players {
        let Some(p) = world.get::<Player>(e) else {
            continue;
        };
        let active = p.lifestate == life::ALIVE
            && !p.has(flags::SLEEPING)
            && !p.has(flags::RECEIVING_SNAPSHOT);
        // `PlayerCache` holds every connected player, loading, asleep or dead too.
        let cached = p.owner.is_some();
        let (model_flags, ducking) = (p.model_state.flags, p.model_state.ducking);
        let who = subject(p, model_flags);
        let pos: rsf_physics::Vec3 = world
            .get::<Transform>(e)
            .map(|t| t.position.into())
            .unwrap_or_default();
        let Some(mut ah) = world.get::<AntiHack>(e).cloned() else {
            continue;
        };
        ah.state.advance(time.delta);
        if !cached && !active {
            world.entity_mut(e).insert(ah);
            continue;
        }
        let now = time.seconds();
        let claimed = (ah.state.path.start(), ah.state.path.end());
        let (tick_dt, finalizing) = (ah.state.dt, ah.state.pending && active);
        // port: BasePlayer.CheckModelState — the tick's model state becomes `modelState`.
        let outcome = finalizing.then(|| {
            ah.model_flags = model_flags;
            let ctx = MoveContext {
                model_flags,
                ducking,
                who,
                ..MoveContext::default()
            };
            ah.state.finalize(&cfg, &game, &env, &ctx, pos, now)
        });
        let who = Subject {
            flying: ah.model_flags & model_flags::FLYING != 0,
            ..who
        };
        let terrain = (terrain_due(&cfg, time.frame, id)
            && !ah.state.should_ignore(&cfg, &who, now))
        .then(|| ah.state.terrain_check(&cfg, &game, &env, pos, now))
        .flatten();
        let kick_reason = ah.state.enforce(&cfg);
        world.entity_mut(e).insert(ah);
        if finalizing && tick_dt > 0.0 {
            super::estimated::update(world, e, claimed.0, claimed.1, tick_dt);
        }
        if let Some(out) = outcome {
            if std::env::var_os("RSF_AHTRACE").is_some() {
                tracing::debug!(target: "rsf_server::validate", "AHTRACE fin {:?} {:?} -> {:?} cheat_t {:?} now {now} flags {model_flags:#x} [player {id}]", out.change, claimed.0, claimed.1, world.get::<AntiHack>(e).map(|a| a.state.player.last_admin_cheat_time));
            }
            if out.change == PositionChange::Valid {
                move_to(world, e, out.position, time.seconds());
            }
            for v in &out.violations {
                let what = v.collider.and_then(|c| phys.world.describe(c));
                let prefab = what.map_or("", |(_, owner)| owner_prefab(world, owner));
                tracing::debug!(
                    target: "rsf_server::validate",
                    "AntiHack {:?} {} (level {}), collider (layer, owner) {what:?} {prefab}, path {:?} -> {:?} [player {id}]",
                    v.kind,
                    v.amount,
                    v.level,
                    claimed.0,
                    claimed.1
                );
            }
            for f in out.forces {
                force(world, e, f.rpc, f.pos);
            }
        }
        if terrain.is_some_and(|t| t.kill) {
            // TODO health model: Hurt(1000, Suicide).
            tracing::info!("AntiHack: inside terrain (terrain_kill)");
        }
        if let Some(r) = kick_reason {
            kick(world, e, &r);
        }
    }
}

/// The prefab path of a dynamic collider's owning entity, for the rejection log.
fn owner_prefab(world: &World, owner: rsf_physics::Owner) -> &str {
    let prefab = world
        .get_resource::<super::NetIndex>()
        .and_then(|ix| ix.0.get(&super::NetId(owner)))
        .and_then(|&e| world.get::<Networkable>(e))
        .map(|n| n.prefab_id);
    match (prefab, world.get_resource::<crate::truth::StringPool>()) {
        (Some(id), Some(pool)) => pool.name(id),
        _ => "",
    }
}

/// port: BasePlayer.Teleport(Vector3) — `MovePosition` (the AntiHack tick path restarts there,
/// `TickCache.Reset`), then `ForcePositionTo` to the owner.
pub fn teleport(world: &mut World, e: Entity, to: crate::math::Vec3) {
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut ah) = world.get_mut::<AntiHack>(e) {
        ah.state.teleport(to.into());
    }
    move_to(world, e, to.into(), now);
    force(world, e, ForceRpc::PositionTo, to.into());
}

/// A validated move: the server position, its broadcast, the group move, tick history, colliders.
fn move_to(world: &mut World, e: Entity, to: rsf_physics::Vec3, now: f32) {
    let Some(mut tf) = world.get_mut::<Transform>(e) else {
        return;
    };
    tf.position = to.into();
    let mut ent = world.entity_mut(e);
    ent.insert(PositionDirty);
    if !ent.contains::<PendingGroupUpdate>() {
        ent.insert(PendingGroupUpdate {
            at: now + GROUP_UPDATE_DELAY,
        });
    }
    tick_history::record(world, e);
    colliders::move_colliders(world, e);
}
