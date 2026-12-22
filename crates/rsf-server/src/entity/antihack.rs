//! Movement AntiHack (rsf-antihack, docs/antihack/ANTIHACK.md) in the tick path: a tick's
//! position joins the player's tick path (`UpdatePositionFromTick`), and every frame the path is
//! finalized (`ServerFinalizePlayers`): a valid move becomes the server position, a rejected one
//! forces the client back. Violation levels over `antihack.maxviolation` kick.

use bevy_ecs::prelude::*;
use rsf_antihack::env::model_flags;
use rsf_antihack::{AntiHackState, Config, ForceRpc, MoveContext, PositionChange, Receipt, Subject, TickInput, terrain_due};
use rsf_proto::generated::global::PlayerTick;

use super::net_cached::with_query;
use super::network::try_schedule_group_update;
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
    /// tick's `ShouldIgnore` reads.
    pub model_flags: i32,
    pub cached: super::antihack_speed::CachedAt,
}

/// Kicks the entity layer asks for; the connection layer carries them out this frame.
#[derive(Resource, Debug, Default)]
pub struct PendingKicks(pub Vec<(ConnId, String)>);

pub use super::antihack_life::{reset, respawn};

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
            args.extend(crate::parent::uid(world, e).to_le_bytes());
            FORCE_POSITION_TO_PARENT_OFFSET
        }
    };
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// AntiHack's clock: every stamp it keeps (violations, admin cheat, in air) is `realtimeSinceStartup`.
pub fn clock(world: &World) -> f32 {
    crate::sim::realtime(world)
}

/// port: BasePlayer.UpdatePositionFromTick — the tick's position (in its parent's space) into the
/// AntiHack tick path; a tick naming another parent is dropped. Riders are not parented to their
/// seat: a tick whose model state (finalized or its own) says mounted is dropped, as vanilla drops
/// a mounted player's.
#[crate::probe::port(this = e)]
pub fn receive_tick(world: &mut World, e: Entity, tick: &PlayerTick) {
    let now = clock(world);
    let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
    let Some((who, mounted)) = world
        .get::<AntiHack>(e)
        .zip(world.get::<Player>(e))
        .map(|(ah, p)| {
            let flags = ah.model_flags | p.model.tick.as_ref().unwrap_or(&p.model_state).flags;
            (subject(p, ah.model_flags), flags & model_flags::MOUNTED != 0)
        })
    else {
        return;
    };
    // A seat's rider names the seat: its ticks are dropped as mounted either way.
    let parent = crate::parent::uid(world, e);
    let input = TickInput {
        position: rsf_physics::v3(tick.position.x, tick.position.y, tick.position.z),
        eye_pos: rsf_physics::v3(tick.eye_pos.x, tick.eye_pos.y, tick.eye_pos.z),
        parent_matches: tick.parent_id.0 == parent,
        mounted: mounted || world.get::<crate::vehicle::Mounted>(e).is_some(),
        stalled: false,
        has_parent: parent != 0,
        who,
    };
    let Some(mut ah) = world.get_mut::<AntiHack>(e) else {
        return;
    };
    match ah.state.receive_tick(&cfg, &input, now) {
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

/// port: BasePlayer.ServerFinalizePlayers,
/// every frame (Inbound) in net id order: the finalize for alive, awake, loaded players; the
/// terrain check (skipping `ShouldIgnore` players) and enforcement for every connected one —
/// that `ShouldIgnore` is what first stamps an admin's `LastAdminCheatTime`, during the join.
/// A replay may pin which frames the terrain check runs on (`clocks::terrain_check_due`).
/// port: AntiHack.ValidateAgainstTerrain
/// port: AntiHack.EnforceViolations
#[crate::probe::hit]
pub fn antihack_frame(world: &mut World) {
    let time = *world.resource::<SimTime>();
    let cfg = world.get_resource_or_init::<AntiHackConfig>().0.clone();
    let phys = world.resource::<Physics>().clone();
    let game = phys.game();
    let mut env = super::antihack_env::LazyEnv::new(world);
    let frame_dts = crate::clocks::frames::take_started(world).unwrap_or_else(|| vec![time.delta]);
    let mut players: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &AntiHack), (), _>(world, |q, world| {
        q.iter(world).map(|(e, n, _)| (n.id.0, e)).collect()
    });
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
        let loading = p.has(flags::RECEIVING_SNAPSHOT);
        let model = p.model.tick.as_ref().unwrap_or(&p.model_state);
        let (model_flags, ducking) = (model.flags, model.ducking);
        let who = subject(p, model_flags);
        let on_ladder = super::player_triggers::in_ladder(world, e);
        // port: BasePlayer.UpdateModelState's `ms.mounted = isMounted` on the finalized state: a
        // stale tick right after a dismount is still dropped as mounted. Gotcha: a client's own
        // mounted bit is kept — ours finalizes between ticks vanilla takes in one frame, where a
        // fuzz tick's junk flags never become vanilla's `modelState` (VEHICLES.md § hunt-7).
        let mounted_bit = if world.get::<crate::vehicle::Mounted>(e).is_some() { model_flags::MOUNTED } else { 0 };
        let finalized_flags = model_flags | mounted_bit;
        let parent = p.parent;
        let slice_due = match crate::clocks::terrain_check_due(world, p.userid) {
            Some(due) => due && cfg.terrain_protection > 0,
            None => terrain_due(&cfg, crate::determinism::start::frame_count(world), id),
        };
        let pos: rsf_physics::Vec3 = world
            .get::<Transform>(e)
            .map(|t| t.position.into())
            .unwrap_or_default();
        let Some(mut ah) = world.get::<AntiHack>(e).cloned() else {
            continue;
        };
        // port: BasePlayer.GatherPlayersToFinalize — vanilla's frames' dts when a replay pins them.
        for &dt in &frame_dts {
            ah.state.advance(dt);
        }
        if !cached && !active {
            world.entity_mut(e).insert(ah);
            continue;
        }
        let now = clock(world);
        let claimed = (ah.state.path.start(), ah.state.path.end());
        let (tick_dt, finalizing) = (ah.state.dt, ah.state.pending && active);
        let cast_before = ah.state.noclip.force_cast_time;
        if ah.state.pending && !loading {
            super::player_model::check_model_state(world, e, cfg.modelstate && ah.state.triggered(now));
        }
        let outcome = finalizing.then(|| {
            ah.model_flags = finalized_flags;
            let ctx = MoveContext { model_flags, ducking, on_ladder, who, ..MoveContext::default() };
            ah.cached = super::antihack_speed::refresh(world, e, pos);
            let ctx = super::antihack_speed::with_player_terms(world, e, cfg.speedhack_water_threshold, ah.cached, ctx);
            let local = crate::parent::antihack::into_world(world, parent, &mut ah.state);
            let mut out = env.with_env(world, e, |env| ah.state.finalize(&cfg, &game, env, &ctx, pos, now));
            if let Some(l) = local {
                l.restore(world, &mut ah.state, &mut out);
            }
            out
        });
        let who = Subject {
            flying: ah.model_flags & model_flags::FLYING != 0,
            ..who
        };
        let terrain = (slice_due && !ah.state.should_ignore(&cfg, &who, now))
            .then(|| env.with_env(world, e, |env| ah.state.terrain_check(&cfg, &game, env, pos, now)))
            .flatten();
        let enforcement = ah.state.enforce(&cfg);
        world.entity_mut(e).insert(ah);
        if finalizing && tick_dt > 0.0 {
            super::estimated::update(world, e, claimed.0, claimed.1, super::estimated::tick_dt(world, e, claimed, tick_dt));
        }
        if let Some(out) = outcome {
            if out.change == PositionChange::Valid {
                let to = crate::parent::set_local(world, e, out.position).unwrap_or(out.position);
                move_to(world, e, to, time.seconds());
                super::antihack_speed::refresh(world, e, to);
                if let Some(view) = super::player_pins::view_angles(world, e)
                    && let Some(mut p) = world.get_mut::<Player>(e)
                {
                    super::body_facing::network_update(&mut p, view);
                }
            }
            super::player_model::set_water_level(world, e);
            for v in &out.violations {
                let what = v.collider.and_then(|c| phys.world.describe(c));
                let prefab = what.map_or("", |(_, owner)| super::antihack_log::owner_prefab(world, owner));
                let part = v.collider.and_then(|c| phys.world.dynamic_bounds(c));
                let at = what.and_then(|(_, owner)| super::antihack_log::owner_transform(world, owner));
                tracing::debug!(
                    target: "rsf_server::validate",
                    "AntiHack {:?} {} (level {}), collider (layer, owner) {what:?} {prefab} part {part:?} at {at:?}, path {:?} -> {:?}, dt {tick_dt} cast {cast_before} [player {id}]",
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
        if let Some(t) = terrain {
            super::antihack_log::inside_terrain(&t.inside);
            if t.kill {
                tracing::debug!(target: "rsf_server::validate", "AntiHack: inside terrain (terrain_kill) at {pos:?} [player {id}]");
                super::life_story::credit_finalized(world, e);
                crate::combat::commands::suicide(world, e);
            }
        }
        if let Some(k) = enforcement {
            super::antihack_log::enforcing(world, e, &k);
            kick(world, e, &k.reason());
        }
    }
}

/// port: BasePlayer.Teleport(Vector3) — `MovePosition` (AntiHack tick path restarts in the parent's
/// space; `ForceUpdateTriggers`: parenting, hurt), `ForcePositionTo`; Harmony first (`plugins::route`).
#[crate::probe::hit]
pub fn teleport(world: &mut World, e: Entity, to: crate::math::Vec3) {
    if !crate::plugins::route::teleport(world, e, to) {
        teleport_unrouted(world, e, to);
    }
}

/// [`teleport`] without Harmony routing (a patched Teleport's original; plugin position writes).
pub fn teleport_unrouted(world: &mut World, e: Entity, to: crate::math::Vec3) {
    let _probe = crate::probe::call(world, "BasePlayer.Teleport", |w| crate::probe::Site {
        ent: crate::probe::ent(w, e),
        user: crate::probe::user(w, e),
        v: vec![("position", to.into())],
    });
    let now = world.resource::<SimTime>().seconds();
    let local = crate::parent::of(world, e).map(|p| crate::parent::to_local(world, p.entity, to.into()));
    if let Some(mut ah) = world.get_mut::<AntiHack>(e) {
        ah.state.teleport(local.unwrap_or(to.into()));
    }
    if let Some(l) = local {
        crate::parent::set_local(world, e, l);
    }
    place(world, e, to.into());
    super::player_grid::move_player(world, e);
    if !super::valid_bounds::test(world, e) {
        // TODO(exact): `OnInvalidPosition` kills here; ours at the next broadcast.
        world.entity_mut(e).insert(PositionDirty);
    } else if super::position_tick::tick(world, e) {
        try_schedule_group_update(&mut world.entity_mut(e), now);
        super::network::send_network_update_position(world, e);
    }
    super::force_triggers::force_update_triggers(world, e, true, true, true);
    force(world, e, ForceRpc::PositionTo, to.into());
}

/// A validated move: the server position, its broadcast, the group move, tick history, colliders.
fn move_to(world: &mut World, e: Entity, to: rsf_physics::Vec3, now: f32) {
    place(world, e, to);
    let mut ent = world.entity_mut(e);
    ent.insert(PositionDirty);
    try_schedule_group_update(&mut ent, now);
}

/// The transform there, with its tick history and colliders.
fn place(world: &mut World, e: Entity, to: rsf_physics::Vec3) {
    let Some(mut tf) = world.get_mut::<Transform>(e) else { return };
    tf.position = to.into();
    tick_history::record(world, e);
    colliders::move_colliders(world, e);
}
