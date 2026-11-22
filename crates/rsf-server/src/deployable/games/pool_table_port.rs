//! `Pooltable`: table layout, the physics tick, idle-reset flag and save. RPC bodies are
//! pool_table_rpc_port. Breadth pass: unwired. The table's invokes, flags and network updates go
//! through [`PooltableHost`].

use rsf_proto::generated::protobuf::{PoolBallData, Pooltable as ProtoPooltable};
use rsf_proto::generated::unityengine::Vector3 as PVector3;

use super::pool_data_port::{Ball, EngineEvent, Pocket, V2, Wall, v2};
use super::pool_game_port::PoolTableGameController;
use super::pool_physics_port::Engine;
use super::pool_rules_port::{GameState, PoolOwner};

/// `Pooltable`'s serialized table fields (prefab defaults).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PooltableParams {
    pub ball_radius: f32,
    pub table_width: f32,
    pub table_height: f32,
    pub pocket_radius: f32,
    pub mouth_width: f32,
    pub cue_ball_start_x: f32,
}

impl Default for PooltableParams {
    fn default() -> Self {
        // TODO(exact): ballRadius is prefab data (field default 0)
        PooltableParams { ball_radius: 0.0, table_width: 1.2, table_height: 0.6, pocket_radius: 0.045, mouth_width: 0.08, cue_ball_start_x: -0.545 }
    }
}

/// `Pooltable` convars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoolConVars {
    pub physics_update_rate: f32,
    pub idle_reset_seconds: f32,
    pub watch_after_shot_seconds: f32,
}

impl Default for PoolConVars {
    fn default() -> Self {
        PoolConVars { physics_update_rate: 64.0, idle_reset_seconds: 180.0, watch_after_shot_seconds: 2.0 }
    }
}

/// `Pooltable`'s invoked methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolTimer {
    UpdateIdleResettable,
    PhysicsTick,
    DismountAllSeatedPlayers,
    SendNetworkUpdateImmediate,
}

/// The table entity as `Pooltable`'s own methods see it.
pub trait PooltableHost: PoolOwner {
    /// `Time.time`
    fn time(&self) -> f32;
    /// `Time.timeAsDouble`
    fn time_as_double(&self) -> f64;
    fn invoke(&mut self, t: PoolTimer, delay: f32);
    fn invoke_repeating(&mut self, t: PoolTimer, delay: f32, rate: f32);
    fn cancel_invoke(&mut self, t: PoolTimer);
    fn is_invoking(&self, t: PoolTimer) -> bool;
    /// `StartSetFlags(SendNetworkUpdate).Set(Reserved1, on)`
    fn set_idle_resettable_flag(&mut self, on: bool);
    fn has_idle_resettable_flag(&self) -> bool;
}

/// `Pooltable`'s server state.
#[derive(Debug, Clone, Default)]
pub struct PooltableState {
    pub params: PooltableParams,
    pub physics_engine: Option<Engine>,
    pub game_controller: Option<PoolTableGameController>,
    /// `timeSinceLastMove` as the `Time.time` it was zeroed.
    pub last_move_time: f32,
    pub was_moving_last_tick: bool,
    pub last_physics_time: f64,
    /// `OnBallPocketed` is combined into the engine's callback.
    pub pocket_hooked: bool,
}

/// The controller fields `DebugPool` prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GcDebug {
    pub state: GameState,
    pub current_index: i32,
    pub shot_id: u32,
}

impl GcDebug {
    pub fn of(gc: Option<&PoolTableGameController>) -> Option<GcDebug> {
        gc.map(|g| GcDebug { state: g.state(), current_index: g.current_index(), shot_id: g.shot_id() })
    }
}

/// `RackRows`: ball ids per rack row, apex first.
pub const RACK_ROWS: [&[i32]; 5] = [&[1], &[9, 2], &[10, 8, 3], &[11, 4, 12, 5], &[13, 6, 14, 15, 7]];

/// port: Pooltable.get_PhysicsRate
#[crate::probe::hit]
pub fn physics_rate(cv: &PoolConVars) -> f32 {
    1.0 / cv.physics_update_rate
}

/// port: Pooltable.get_CueBallStartPosition
#[crate::probe::hit]
pub fn cue_ball_start_position(p: &PooltableParams) -> V2 {
    v2(p.cue_ball_start_x, 0.0)
}

/// port: Pooltable.ServerInit (after base): `UpdateIdleResettable` every second.
#[crate::probe::hit]
pub fn server_init(host: &mut dyn PooltableHost) {
    host.invoke_repeating(PoolTimer::UpdateIdleResettable, 1.0, 1.0);
}

/// port: Pooltable.UpdateIdleResettable — `Reserved1` while a game sat untouched past `idle_reset_seconds`.
#[crate::probe::hit]
pub fn update_idle_resettable(s: &PooltableState, cv: &PoolConVars, host: &mut dyn PooltableHost) {
    let idle = host.time() - s.last_move_time;
    let on = s.game_controller.as_ref().is_some_and(|g| g.has_game()) && idle > cv.idle_reset_seconds;
    host.set_idle_resettable_flag(on);
}

/// port: Pooltable.Save — network saves only: every ball (kinematic = pocketed), then the controller.
#[crate::probe::hit]
pub fn save(s: &PooltableState, for_disk: bool) -> Option<ProtoPooltable> {
    if for_disk {
        return None;
    }
    let mut msg = ProtoPooltable::default();
    if let Some(e) = s.physics_engine.as_ref().filter(|e| e.is_ready()) {
        msg.pool_balls = e.balls.iter().map(|b| PoolBallData { position: pv3(b.position), velocity: pv3(b.velocity), pocketed: b.is_kinematic }).collect();
    }
    if let Some(gc) = &s.game_controller {
        gc.save(&mut msg);
    }
    Some(msg)
}

fn pv3(v: V2) -> PVector3 {
    PVector3 { x: v.x, y: v.y, z: 0.0 }
}

/// port: Pooltable.InitShared (after base): a fresh controller, the table and rack, the pocket
/// hook, then `PhysicsTick` every `PhysicsRate`.
#[crate::probe::hit]
pub fn init_shared(s: &mut PooltableState, cv: &PoolConVars, host: &mut dyn PooltableHost) {
    if s.physics_engine.is_none() {
        s.physics_engine = Some(Engine::new());
    }
    s.game_controller = Some(PoolTableGameController::new(host));
    if let Some(e) = s.physics_engine.as_mut() {
        setup_table(e, &s.params);
    }
    standard_pool_ball_setup(s, host);
    s.pocket_hooked = s.physics_engine.is_some();
    s.last_physics_time = host.time_as_double();
    host.invoke_repeating(PoolTimer::PhysicsTick, 0.0, physics_rate(cv));
}

/// port: Pooltable.DestroyShared (after base)
#[crate::probe::hit]
pub fn destroy_shared(s: &mut PooltableState, host: &mut dyn PooltableHost) {
    if host.is_invoking(PoolTimer::PhysicsTick) {
        host.cancel_invoke(PoolTimer::PhysicsTick);
    }
    s.pocket_hooked = false;
    if let Some(mut e) = s.physics_engine.take() {
        e.enter_pool();
    }
    s.game_controller = None;
    for t in [PoolTimer::UpdateIdleResettable, PoolTimer::DismountAllSeatedPlayers] {
        if host.is_invoking(t) {
            host.cancel_invoke(t);
        }
    }
}

/// port: Pooltable.Load (after base) — server side: the controller's fields.
#[crate::probe::hit]
pub fn load(s: &mut PooltableState, msg: Option<&ProtoPooltable>) {
    if let (Some(p), Some(gc)) = (msg, s.game_controller.as_mut()) {
        gc.load(Some(p));
    }
}

/// port: Pooltable.IsBallPocketed — `Balls[ballId]` indexes the list, not the id.
#[crate::probe::hit]
pub fn is_ball_pocketed(engine: Option<&Engine>, ball_id: i32) -> bool {
    let Some(e) = engine.filter(|e| e.is_ready()) else { return false };
    // TODO(exact): an index past the list throws in vanilla
    usize::try_from(ball_id).ok().and_then(|i| e.balls.get(i)).is_some_and(|b| b.is_kinematic)
}

/// port: Pooltable.RespotCueBallAfterFoul — the cue ball back to its spot, still, live.
#[crate::probe::hit]
pub fn respot_cue_ball_after_foul(engine: Option<&mut Engine>, owner: &mut dyn PoolOwner, gc: Option<GcDebug>) {
    let Some(e) = engine.filter(|e| e.is_ready() && !e.balls.is_empty()) else { return };
    e.set_ball_position(0, owner.cue_ball_start_position());
    e.set_ball_velocity(0, V2::ZERO);
    e.set_ball_is_kinematic(0, false);
    debug_pool(owner, gc, "RespotCueBallAfterFoul");
    owner.send_network_update_immediate();
}

/// port: Pooltable.DebugPool — only with `debug_pool`.
#[crate::probe::hit]
pub fn debug_pool(owner: &mut dyn PoolOwner, gc: Option<GcDebug>, message: &str) {
    if !owner.debug_pool() {
        return;
    }
    let table = owner.net_id().map_or_else(|| "n/a".to_string(), |id| id.to_string());
    let state = gc.map_or_else(|| "null".to_string(), |g| format!("{:?}", g.state));
    let idx = gc.map_or(-1, |g| g.current_index);
    let shot = gc.map_or(0, |g| g.shot_id);
    owner.log(format!("[PoolTable] table={table} gcState={state} currentIndex={idx} serverShotId={shot} predictedShotId=n/a lastApplied=n/a | {message}"));
}

/// port: Pooltable.PhysicsTick — catch up whole `PhysicsRate` steps (≤ 32) while balls move; the
/// moving → stopped edge evaluates the shot and dismounts after `watch_after_shot_seconds`.
#[crate::probe::hit]
pub fn physics_tick(s: &mut PooltableState, cv: &PoolConVars, host: &mut dyn PooltableHost) {
    let rate = physics_rate(cv);
    let PooltableState { physics_engine, game_controller, last_physics_time, was_moving_last_tick, pocket_hooked, .. } = s;
    let Some(engine) = physics_engine.as_mut().filter(|e| e.is_ready()) else { return };
    let moving = engine.has_moving_balls();
    if moving {
        let n = ((host.time_as_double() - *last_physics_time) / f64::from(rate)) as i32;
        let n = n.clamp(0, 32);
        for _ in 0..n {
            let mut on = |e: &mut Engine, ev: EngineEvent| {
                if let EngineEvent::BallPocketed(id) = ev
                    && *pocket_hooked
                {
                    on_ball_pocketed(e, game_controller.as_mut(), host, id);
                }
            };
            engine.tick(rate, &mut on);
        }
        *last_physics_time += f64::from(n) * f64::from(rate);
        if host.time_as_double() - *last_physics_time > f64::from(rate * 32.0) {
            *last_physics_time = host.time_as_double();
        }
        if n > 0 {
            host.send_network_update();
        }
    } else {
        *last_physics_time = host.time_as_double();
        if *was_moving_last_tick {
            let gc = GcDebug::of(game_controller.as_ref());
            debug_pool(host, gc, "PhysicsTick transition moving->stopped");
            if let Some(gc) = game_controller.as_mut() {
                gc.on_balls_stopped(host, Some(engine));
            }
            host.cancel_invoke(PoolTimer::DismountAllSeatedPlayers);
            host.invoke(PoolTimer::DismountAllSeatedPlayers, cv.watch_after_shot_seconds);
        }
    }
    *was_moving_last_tick = moving;
}

/// port: Pooltable.OnBallPocketed — the ball goes kinematic, the controller hears it, an immediate update.
#[crate::probe::hit]
pub fn on_ball_pocketed(engine: &mut Engine, mut gc: Option<&mut PoolTableGameController>, host: &mut dyn PooltableHost, ball_id: i32) {
    engine.set_ball_is_kinematic(ball_id, true);
    if let Some(g) = gc.as_deref_mut() {
        g.on_ball_pocketed(host, Some(engine), ball_id);
    }
    debug_pool(host, GcDebug::of(gc.as_deref()), &format!("OnBallPocketed ballId={ball_id}"));
    host.send_network_update_immediate();
}

/// port: Pooltable.BuildStartingLayout — the cue ball, then 1..=15 racked from x = 0.4.
#[crate::probe::hit]
pub fn build_starting_layout(p: &PooltableParams) -> Vec<(i32, V2)> {
    let mut list = vec![(0, cue_ball_start_position(p))];
    let spacing = (f64::from(p.ball_radius) * 2.0 + f64::from(0.01f32)) as f32;
    let row_x = spacing * 0.866;
    let row_y = spacing;
    let origin = v2(0.4, 0.0);
    let mut slots = [V2::ZERO; 16];
    for (i, row) in RACK_ROWS.iter().enumerate() {
        for (j, &id) in row.iter().enumerate() {
            let y = ((f64::from(j as f32) - f64::from((row.len() - 1) as f32) * 0.5) * f64::from(row_y)) as f32;
            slots[id as usize] = origin.add(v2(row_x * i as f32, y));
        }
    }
    list.extend((1..=15).map(|k| (k, slots[k as usize])));
    list
}

/// port: Pooltable.StandardPoolBallSetup — every ball at its rack spot; an update 0.1 s later.
#[crate::probe::hit]
pub fn standard_pool_ball_setup(s: &mut PooltableState, host: &mut dyn PooltableHost) {
    let layout = build_starting_layout(&s.params);
    // TODO(exact): vanilla null-derefs without an engine
    if let Some(e) = s.physics_engine.as_mut() {
        for (id, position) in layout {
            e.add_ball(Ball { id, position, velocity: V2::ZERO, radius: s.params.ball_radius, is_kinematic: false });
        }
    }
    host.invoke(PoolTimer::SendNetworkUpdateImmediate, 0.1);
}

/// port: Pooltable.ResetBallsToRack
#[crate::probe::hit]
pub fn reset_balls_to_rack(s: &mut PooltableState) {
    let layout = build_starting_layout(&s.params);
    let Some(e) = s.physics_engine.as_mut().filter(|e| e.is_ready()) else { return };
    for (id, pos) in layout {
        e.set_ball_is_kinematic(id, false);
        e.set_ball_position(id, pos);
    }
}

/// port: Pooltable.SetupTable — six pockets (corners, then the side middles), six cushions
/// leaving `mouthWidth` gaps.
#[crate::probe::hit]
pub fn setup_table(e: &mut Engine, p: &PooltableParams) {
    let hw = p.table_width / 2.0;
    let hh = p.table_height / 2.0;
    let m = p.mouth_width;
    let side = p.mouth_width * 0.8;
    for pos in [v2(-hw, -hh), v2(hw, -hh), v2(-hw, hh), v2(hw, hh), v2(0.0, -hh), v2(0.0, hh)] {
        e.add_pocket(Pocket { position: pos, radius: p.pocket_radius });
    }
    let walls = [
        (v2(-hw + m, -hh), v2(-side / 2.0, -hh), V2::UP),
        (v2(side / 2.0, -hh), v2(hw - m, -hh), V2::UP),
        (v2(-hw + m, hh), v2(-side / 2.0, hh), V2::DOWN),
        (v2(side / 2.0, hh), v2(hw - m, hh), V2::DOWN),
        (v2(-hw, -hh + m), v2(-hw, hh - m), V2::RIGHT),
        (v2(hw, -hh + m), v2(hw, hh - m), V2::LEFT),
    ];
    for (a, b, normal) in walls {
        e.add_wall(Wall { a, b, normal });
    }
}
