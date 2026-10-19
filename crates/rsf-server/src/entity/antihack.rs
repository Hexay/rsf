//! Movement AntiHack (rsf-antihack, docs/antihack/ANTIHACK.md) in the tick path: a tick's
//! position joins the player's tick path (`UpdatePositionFromTick`), and every frame the path is
//! finalized (`ServerFinalizePlayers`): a valid move becomes the server position, a rejected one
//! forces the client back. Violation levels over `antihack.maxviolation` kick.

use bevy_ecs::prelude::*;
use rsf_antihack::{
    AntiHackState, Config, ForceRpc, MoveContext, OceanOnly, PositionChange, Receipt, TickInput,
    terrain_due,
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
pub struct AntiHack(pub AntiHackState);

/// Kicks the entity layer asks for; the connection layer carries them out this frame.
#[derive(Resource, Debug, Default)]
pub struct PendingKicks(pub Vec<(ConnId, String)>);

/// port: BasePlayer.RespawnAt's AntiHack reset — a fresh state at the spawn.
pub fn reset(world: &mut World, e: Entity) {
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
        return;
    };
    world
        .entity_mut(e)
        .insert(AntiHack(AntiHackState::new(pos.into())));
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

/// port: BasePlayer.UpdatePositionFromTick — the tick's position into the AntiHack tick path
/// (no parents or mounts yet; admins are not exempted: no `ShouldIgnore` auth levels yet).
pub fn receive_tick(world: &mut World, e: Entity, tick: &PlayerTick, now: f32) {
    let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
    let input = TickInput {
        position: rsf_physics::v3(tick.position.x, tick.position.y, tick.position.z),
        eye_pos: rsf_physics::v3(tick.eye_pos.x, tick.eye_pos.y, tick.eye_pos.z),
        parent_matches: tick.parent_id.0 == 0,
        mounted: false,
        stalled: false,
        has_parent: false,
        ignore: false,
    };
    let Some(mut ah) = world.get_mut::<AntiHack>(e) else {
        return;
    };
    match ah.0.receive_tick(&cfg, &input, now) {
        Receipt::Added | Receipt::Dropped => {}
        Receipt::Rejected { force_to, too_far } => {
            tracing::debug!(
                target: "rsf_server::validate",
                "AntiHack tick rejected (too_far {too_far}): forced to {force_to:?}"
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
/// every frame (Inbound) for alive, awake, loaded players, in net id order.
pub fn antihack_frame(world: &mut World) {
    let time = *world.resource::<SimTime>();
    let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
    let phys = world.resource::<Physics>().clone();
    let game = phys.game();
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
        let ctx = MoveContext {
            model_flags: p.model_state.flags,
            ducking: p.model_state.ducking,
            ..MoveContext::default()
        };
        let pos: rsf_physics::Vec3 = world
            .get::<Transform>(e)
            .map(|t| t.position.into())
            .unwrap_or_default();
        let Some(mut ah) = world.get::<AntiHack>(e).cloned() else {
            continue;
        };
        ah.0.advance(time.delta);
        if !active {
            world.entity_mut(e).insert(ah);
            continue;
        }
        let claimed = (ah.0.path.start(), ah.0.path.end());
        let outcome = ah.0.pending.then(|| {
            ah.0.finalize(&cfg, &game, &OceanOnly, &ctx, pos, time.seconds())
        });
        let terrain = terrain_due(&cfg, time.frame, id)
            .then(|| {
                ah.0.terrain_check(&cfg, &game, &OceanOnly, pos, time.seconds())
            })
            .flatten();
        let kick_reason = ah.0.enforce(&cfg);
        world.entity_mut(e).insert(ah);
        if let Some(out) = outcome {
            if out.change == PositionChange::Valid {
                move_to(world, e, out.position, time.seconds());
            }
            for v in &out.violations {
                let what = v.collider.and_then(|c| phys.world.describe(c));
                tracing::debug!(
                    target: "rsf_server::validate",
                    "AntiHack {:?} {} (level {}), collider (layer, owner) {what:?}, path {:?} -> {:?}",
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

/// port: BasePlayer.Teleport(Vector3) — `MovePosition` (the AntiHack tick path restarts there,
/// `TickCache.Reset`), then `ForcePositionTo` to the owner.
pub fn teleport(world: &mut World, e: Entity, to: crate::math::Vec3) {
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut ah) = world.get_mut::<AntiHack>(e) {
        ah.0.teleport(to.into());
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
