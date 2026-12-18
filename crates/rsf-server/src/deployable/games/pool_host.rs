//! The pool table entity as the `Pooltable` ports see it ([`Host`]). The ports run on the table's
//! state copied out of its [`Pool`]; whatever reaches the wire or another entity is queued as an
//! [`Op`] and run in call order once the state is back, so a send's `Save` sees the new state.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::pool_data_port::V2;
use super::pool_rules_port::{Phrase, PoolOwner, PoolRpc, ToastStyle};
use super::pool_spline_port::{TableFrame, get_closest_distance_world, try_find_free_spline_distance, try_get_spline_pose};
use super::pool_table_port::{PoolTimer, PooltableHost, PooltableParams, PooltableState, cue_ball_start_position};
use super::pool_table_rpc_port::PooltableRpcHost;
use super::{Timer, timer};
use crate::deployable::ctx::{self, Args};

/// `Pooltable`'s server state and `playerMountables` (userid, mountable; insertion order).
#[derive(Component, Debug, Clone, Default)]
pub struct Pool {
    pub s: PooltableState,
    pub mountables: Vec<(u64, Entity)>,
}

pub enum Op {
    Update,
    UpdateNow,
    Flag(bool),
    GroupRpc(&'static str, Args),
    Effect(String),
    Mount { player: Entity, pos: Vec3, rot: Quat, distance: f32 },
    DismountAll,
}

pub struct Host<'w> {
    pub world: &'w mut World,
    pub e: Entity,
    pub params: PooltableParams,
    pub ops: Vec<Op>,
}

pub(super) fn pool_timer(t: PoolTimer) -> super::super::Timer {
    timer(match t {
        PoolTimer::UpdateIdleResettable => Timer::PoolIdle,
        PoolTimer::PhysicsTick => Timer::PoolPhysics,
        PoolTimer::DismountAllSeatedPlayers => Timer::PoolDismountAll,
        PoolTimer::SendNetworkUpdateImmediate => Timer::PoolUpdateNow,
    })
}

impl PoolOwner for Host<'_> {
    fn show_tooltips(&self) -> bool {
        false // TODO(exact): the `pool.show_tooltips` convar (default false)
    }
    fn debug_pool(&self) -> bool {
        false
    }
    fn net_id(&self) -> Option<u64> {
        Some(ctx::net_id(self.world, self.e))
    }
    fn display_name(&self, userid: u64) -> Option<String> {
        let p = crate::admin::find_by_id(self.world, userid)?;
        self.world.get::<crate::entity::player::Player>(p).map(|p| p.name.clone())
    }
    fn show_toast(&mut self, _userid: u64, _style: ToastStyle, _phrase: Phrase, _args: &[String]) {
        // TODO(exact): pool toasts; unreachable while show_tooltips is off
    }
    fn client_rpc(&mut self, rpc: PoolRpc) {
        let (name, args) = match rpc {
            PoolRpc::ClientOnGameStarted(a, b) => ("ClientOnGameStarted", Args::new().u64(a).u64(b)),
            PoolRpc::ClientOnGameEnded(w) => ("ClientOnGameEnded", Args::new().u64(w)),
            PoolRpc::ClientOnGroupsAssigned(a, b) => ("ClientOnGroupsAssigned", Args::new().i32(a).i32(b)),
        };
        self.ops.push(Op::GroupRpc(name, args));
    }
    fn send_network_update(&mut self) {
        self.ops.push(Op::Update);
    }
    fn send_network_update_immediate(&mut self) {
        self.ops.push(Op::UpdateNow);
    }
    fn play_win_effect(&mut self) {
        // TODO(exact): winEffect (pooltable.confetti) at the table, up
        self.ops.push(Op::Effect("assets/prefabs/deployable/pooltable/effects/pooltable.confetti.prefab".into()));
    }
    fn log(&mut self, line: String) {
        tracing::debug!(target: "rsf_server::pool", "{line}");
    }
    fn cue_ball_start_position(&self) -> V2 {
        cue_ball_start_position(&self.params)
    }
}

impl PooltableHost for Host<'_> {
    fn time(&self) -> f32 {
        ctx::now(self.world)
    }
    fn time_as_double(&self) -> f64 {
        // TODO(exact): Time.timeAsDouble; SimTime's f64 seconds
        self.world.resource::<crate::sim::SimTime>().now.as_secs_f64()
    }
    fn invoke(&mut self, t: PoolTimer, delay: f32) {
        ctx::invoke(self.world, self.e, pool_timer(t), delay);
    }
    fn invoke_repeating(&mut self, t: PoolTimer, delay: f32, rate: f32) {
        ctx::invoke_repeating(self.world, self.e, pool_timer(t), delay, rate);
    }
    fn cancel_invoke(&mut self, t: PoolTimer) {
        ctx::cancel(self.world, self.e, pool_timer(t));
    }
    fn is_invoking(&self, t: PoolTimer) -> bool {
        ctx::is_invoking(self.world, self.e, pool_timer(t))
    }
    fn set_idle_resettable_flag(&mut self, on: bool) {
        self.ops.push(Op::Flag(on));
    }
    fn has_idle_resettable_flag(&self) -> bool {
        ctx::has(self.world, self.e, crate::base::flags::RESERVED1)
    }
}

impl PooltableRpcHost for Host<'_> {
    /// port: Pooltable.MountPlayerAtTable — the spline pose nearest the player, free of clutter;
    /// the spawn and mount run with the other queued ops.
    #[crate::probe::hit]
    fn mount_player_at_table(&mut self, s: &mut PooltableState, userid: u64) {
        let Some(spline) = ctx::prefab(self.world, self.e).and_then(|p| p.components.world_splines.first()).cloned() else { return };
        if s.physics_engine.as_ref().is_some_and(|e| e.has_moving_balls()) {
            return;
        }
        if self.world.get::<Pool>(self.e).is_some_and(|p| !p.mountables.is_empty()) {
            return;
        }
        let Some(player) = crate::admin::find_by_id(self.world, userid) else { return };
        self.cancel_invoke(PoolTimer::DismountAllSeatedPlayers);
        let frame = TableFrame::new(self.world, self.e, &spline);
        let player_pos = crate::entity::bounds::world_frame(self.world, player).0;
        let preferred = get_closest_distance_world(&frame, player_pos);
        let engine = s.physics_engine.as_ref();
        let Some(distance) = try_find_free_spline_distance(self.world, self.e, &self.params, engine, &frame, preferred) else { return };
        let Some((pos, rot)) = try_get_spline_pose(&self.params, engine, &frame, distance) else { return };
        self.ops.push(Op::Mount { player, pos, rot, distance });
        if let Some(gc) = s.game_controller.as_mut() {
            gc.on_player_joined(self, userid);
        }
        s.last_move_time = self.time();
    }
    fn dismount_all_seated_players(&mut self) {
        self.ops.push(Op::DismountAll);
    }
    fn run_reset_game_effect(&mut self) {
        self.ops.push(Op::Effect("assets/prefabs/deployable/pooltable/effects/pool-table-rack.prefab".into()));
    }
    fn client_on_shot_fired(&mut self, dir: Vec3, force: f32, shot_id: u32) {
        self.ops.push(Op::GroupRpc("ClientOnShotFired", Args::new().vec3([dir.x, dir.y, dir.z]).f32(force).u32(shot_id)));
    }
}

const MOUNTABLE: &str = "assets/prefabs/deployable/pooltable/pooltable.mountable.prefab";

/// Runs the queued ops in order.
pub fn flush(world: &mut World, e: Entity, ops: Vec<Op>) {
    for op in ops {
        match op {
            Op::Update => ctx::update(world, e),
            Op::UpdateNow => ctx::update_now(world, e),
            Op::Flag(on) => ctx::set(world, e, crate::base::flags::RESERVED1, on),
            Op::GroupRpc(name, args) => ctx::rpc_group(world, e, name, args),
            Op::Effect(path) => {
                let at = crate::entity::bounds::world_frame(world, e).0;
                crate::combat::effects::run_at(world, &path, at, rsf_physics::v3(0.0, 1.0, 0.0), 0);
            }
            Op::Mount { player, pos, rot, distance } => mount(world, e, player, pos, rot, distance),
            Op::DismountAll => dismount_all(world, e),
        }
    }
}

/// `MountPlayerAtTable`'s spawn: the mountable parented to the table before `Spawn`, the player
/// seated, then `RPC_OpenPoolUI` to them.
fn mount(world: &mut World, table: Entity, player: Entity, pos: Vec3, rot: Quat, _distance: f32) {
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(MOUNTABLE) else { return };
    let stored = crate::entity::bounds::StoredRotation::new(rot);
    let euler = stored.euler;
    let Some(m) = crate::entity::spawn::create_prefab_with(world, None, prefab, pos.into(), euler, crate::math::Vec3::new(1.0, 1.0, 1.0), stored) else { return };
    crate::children::parenting::set_parent(world, m, Some(table), 0, true, false);
    crate::entity::spawn::finish_entity(world, m);
    let userid = ctx::userid(world, player);
    if let Some(mut p) = world.get_mut::<Pool>(table) {
        p.mountables.retain(|(u, _)| *u != userid);
        p.mountables.push((userid, m));
    }
    // TODO(exact): PooltableMountable.SplineDistance (RPC_UpdateSplineDistance's walk is unported)
    let anchor = crate::vehicle::mount::anchor_position(world, m);
    crate::vehicle::mount::mount_player(world, player, m, anchor.into());
    ctx::rpc_player(world, table, player, "RPC_OpenPoolUI", Args::new());
}

/// port: Pooltable.DismountAllSeatedPlayers — each live mountable's riders off, then the list cleared.
#[crate::probe::hit]
pub fn dismount_all(world: &mut World, table: Entity) {
    let list: Vec<Entity> = world.get::<Pool>(table).map(|p| p.mountables.iter().map(|m| m.1).collect()).unwrap_or_default();
    for m in list {
        if world.get_entity(m).is_ok() {
            crate::vehicle::dismount::dismount_all_players(world, m);
        }
    }
    if let Some(mut p) = world.get_mut::<Pool>(table) {
        p.mountables.clear();
    }
}
