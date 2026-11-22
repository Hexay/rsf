//! `Pooltable` RPC bodies after their guards (`IsVisible(3)` / `MaxDistance(3)`, a player that
//! `CanInteract`). Breadth pass: unwired. Mounting walks the table spline and spawns the
//! mountable: the host's.

use rsf_physics::{Vec3, v3};

use super::pool_data_port::v2;
use super::pool_game_port::PoolTableGameController;
use super::pool_rules_port::GameState;
use super::pool_table_port::{PoolTimer, PooltableHost, PooltableState, reset_balls_to_rack};
use crate::math::{mathf, unity};

/// What only the table entity can do for its RPCs.
pub trait PooltableRpcHost: PooltableHost {
    /// `Pooltable.MountPlayerAtTable` (spline pose, mountable spawn, `RPC_OpenPoolUI`, `OnPlayerJoined`).
    fn mount_player_at_table(&mut self, s: &mut PooltableState, userid: u64);
    /// `Pooltable.DismountAllSeatedPlayers`
    fn dismount_all_seated_players(&mut self);
    /// `resetGameEffect` at the table, up.
    fn run_reset_game_effect(&mut self);
    /// `ClientRPC(NetworkGroup("ClientOnShotFired"), dir, force, shotId)`
    fn client_on_shot_fired(&mut self, dir: Vec3, force: f32, shot_id: u32);
}

fn controller<'a>(s: &'a mut PooltableState, host: &mut dyn PooltableHost) -> &'a mut PoolTableGameController {
    s.game_controller.get_or_insert_with(|| PoolTableGameController::new(host))
}

/// port: Pooltable.RPC_StartSinglePlayerGame → BeginGame(solo)
/// port: Pooltable.RPC_StartMultiplayerGame
/// port: Pooltable.BeginGame — only with no game running; a solo player is seated at once.
#[crate::probe::hit]
pub fn begin_game(s: &mut PooltableState, host: &mut dyn PooltableRpcHost, userid: u64, solo: bool) {
    if s.game_controller.as_ref().is_some_and(|g| g.has_game()) {
        return;
    }
    controller(s, host).start_new_game(host, userid, solo);
    s.last_move_time = host.time();
    if solo {
        host.mount_player_at_table(s, userid);
    }
}

/// port: Pooltable.CanPlayerMove — the current player while a shot is awaited.
#[crate::probe::hit]
pub fn can_player_move(s: &PooltableState, player_id: u64) -> bool {
    s.game_controller.as_ref().is_some_and(|g| g.state() == GameState::WaitingForShot && g.current_player_id() == player_id)
}

/// port: Pooltable.RPC_JoinGame
#[crate::probe::hit]
pub fn rpc_join_game(s: &mut PooltableState, host: &mut dyn PooltableRpcHost, userid: u64) {
    if let Some(gc) = s.game_controller.as_mut() {
        gc.add_second_player(host, userid);
    }
}

/// port: Pooltable.RPC_RequestMount
#[crate::probe::hit]
pub fn rpc_request_mount(s: &mut PooltableState, host: &mut dyn PooltableRpcHost, userid: u64) {
    if s.game_controller.as_ref().is_some_and(|g| g.has_game() && g.can_mount(userid)) {
        host.mount_player_at_table(s, userid);
    }
}

/// port: Pooltable.RPC_RequestShoot — after the read: a flat direction clamped to 1, force 1..8;
/// a near-zero direction is ignored.
#[crate::probe::hit]
pub fn rpc_request_shoot(s: &mut PooltableState, host: &mut dyn PooltableRpcHost, userid: u64, dir: Vec3, force: f32) {
    if host.is_invoking(PoolTimer::DismountAllSeatedPlayers) {
        return;
    }
    let Some(gc) = s.game_controller.as_ref() else { return };
    if !gc.can_shoot(host, userid) {
        return;
    }
    if !(dir.x.is_finite() && dir.y.is_finite() && dir.z.is_finite()) || !force.is_finite() {
        return;
    }
    let dir = clamp_magnitude(v3(dir.x, 0.0, dir.z), 1.0);
    let force = mathf::clamp(force, 1.0, 8.0);
    if unity::sqr_magnitude(dir) <= mathf::EPSILON {
        return;
    }
    let Some(gc) = s.game_controller.as_mut() else { return };
    gc.on_shot_fired(host);
    let shot_id = gc.shot_id();
    s.last_move_time = host.time();
    apply_shot_shared(s, host, dir, force);
    host.client_on_shot_fired(dir, force, shot_id);
    host.send_network_update_immediate();
}

/// `Vector3.ClampMagnitude` — TODO(exact): not in rsf-unity; `normalized * max` past `max²`.
fn clamp_magnitude(v: Vec3, max: f32) -> Vec3 {
    if f64::from(unity::sqr_magnitude(v)) > f64::from(max) * f64::from(max) { unity::scale_v(unity::normalized_v(v), max) } else { v }
}

/// port: Pooltable.ApplyShotShared — force 0..10 along (x, z) into the cue ball.
#[crate::probe::hit]
pub fn apply_shot_shared(s: &mut PooltableState, host: &dyn PooltableHost, dir: Vec3, force: f32) {
    let force = mathf::clamp(force, 0.0, 10.0);
    let f = v2(dir.x, dir.z).scale(force);
    // TODO(exact): vanilla null-derefs without an engine
    if let Some(e) = s.physics_engine.as_mut() {
        e.apply_force(0, f);
    }
    s.last_physics_time = host.time_as_double();
}

/// port: Pooltable.CanResetGame — a finished game always; a live one by a participant, or by
/// anyone once idle-resettable.
#[crate::probe::hit]
pub fn can_reset_game(s: &PooltableState, host: &dyn PooltableHost, userid: u64) -> bool {
    let Some(gc) = s.game_controller.as_ref().filter(|g| g.has_game()) else { return false };
    match gc.state() {
        GameState::NotPlaying | GameState::WaitingForPlayers | GameState::BallsMoving => false,
        GameState::GameOver => true,
        GameState::WaitingForShot => host.has_idle_resettable_flag() || gc.is_participant(userid),
    }
}

/// port: Pooltable.CanCancelGame — a participant while waiting for the second player.
#[crate::probe::hit]
pub fn can_cancel_game(s: &PooltableState, userid: u64) -> bool {
    s.game_controller.as_ref().is_some_and(|g| g.state() == GameState::WaitingForPlayers && g.is_participant(userid))
}

/// port: Pooltable.RPC_RequestResetGame
#[crate::probe::hit]
pub fn rpc_request_reset_game(s: &mut PooltableState, host: &mut dyn PooltableRpcHost, userid: u64) {
    if can_reset_game(s, host, userid) {
        reset_game_state(s, host);
    }
}

/// port: Pooltable.RPC_RequestCancelGame
#[crate::probe::hit]
pub fn rpc_request_cancel_game(s: &mut PooltableState, host: &mut dyn PooltableRpcHost, userid: u64) {
    if can_cancel_game(s, userid) {
        reset_game_state(s, host);
    }
}

/// port: Pooltable.ResetGameState — everyone off, balls racked, controller reset, immediate update, effect.
#[crate::probe::hit]
pub fn reset_game_state(s: &mut PooltableState, host: &mut dyn PooltableRpcHost) {
    host.cancel_invoke(PoolTimer::DismountAllSeatedPlayers);
    host.dismount_all_seated_players();
    reset_balls_to_rack(s);
    controller(s, host).reset_to_initial_state(host);
    host.send_network_update_immediate();
    host.run_reset_game_effect();
}
