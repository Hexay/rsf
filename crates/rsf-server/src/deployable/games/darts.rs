//! Darts boards: the single- and multiplayer game controllers' server state. Joining a
//! multiplayer game happens when a player mounts the board's `DartsGameMountable`
//! (`DartsGameMountable.PlayerMounted`), which the vehicle mount does not call: only the single
//! player's starter is ever in a game. The dart sync vars and leaderboard are not networked.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `ConVar.DartsGame.scoreTarget` / `needDoubleToWin` defaults.
const SCORE_TARGET: i32 = 301;
const NEED_DOUBLE_TO_WIN: bool = true;
/// `DartsGameBoard.BullScore`
const BULL_SCORE: i32 = 25;

/// `IDartsGameController.DartsGameState` (`NotPlaying` only lives inside a disposed controller).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[allow(clippy::enum_variant_names)]
enum State {
    PreGame,
    InGame,
    PostGame,
}

/// `DartsPlayerData` (its state and leaderboard fields aside).
#[derive(Debug, Clone, Copy, Default)]
struct PlayerData {
    user: u64,
    thrown: i32,
    thrown_this_turn: i32,
    score: i32,
    score_this_turn: i32,
    turn: i32,
    time_taken: f32,
}

impl PlayerData {
    fn join(&mut self, user: u64) {
        *self = Self { user, ..Self::default() };
    }
}

/// `DartsGameBoard.GameController` (`None` = no controller).
#[derive(Component, Debug, Clone, Default)]
pub struct Darts {
    game: Option<Game>,
    last_used_dart: u8,
}

#[derive(Debug, Clone)]
struct Game {
    multi: bool,
    state: State,
    active: usize,
    players: Vec<PlayerData>,
}

impl Game {
    fn active(&self) -> &PlayerData {
        &self.players[self.active]
    }
    fn in_game(&self, user: u64) -> bool {
        if self.multi { self.players.iter().any(|p| p.user == user) } else { self.active().user == user }
    }
    fn in_progress(&self) -> bool {
        self.state >= State::PreGame
    }
    fn players_turn(&self, user: u64) -> bool {
        self.in_progress() && self.active().user == user
    }
    /// `CanPlay`
    fn can_play(&self, user: u64) -> bool {
        if !self.multi {
            return !(self.in_progress() && self.active().user != 0) || self.active().user == user;
        }
        match self.state {
            State::PostGame => true,
            State::PreGame | State::InGame => {
                (self.in_game(user) && self.players_turn(user)) || (self.active().user == 0 && !self.in_game(user))
            }
        }
    }
}

fn controller(world: &World, e: Entity) -> Option<Game> {
    world.get::<Darts>(e).and_then(|d| d.game.clone())
}

fn store(world: &mut World, e: Entity, game: Option<Game>) {
    let mut d = world.get::<Darts>(e).cloned().unwrap_or_default();
    d.game = game;
    world.entity_mut(e).insert(d);
}

/// `DartsGameBoard.NewTurn`
fn new_turn(world: &mut World, e: Entity) {
    if let Some(mut d) = world.get_mut::<Darts>(e) {
        d.last_used_dart = 0;
    }
}

/// The board's `DartsGameMountable` child.
fn mountable(world: &mut World, e: Entity) -> Option<Entity> {
    crate::children::children_of(world, e).into_iter().find(|&c| ctx::is(world, c, "DartsGameMountable"))
}

/// `IsAtBoard`: the player sits on the board's mountable.
fn at_board(world: &mut World, e: Entity, player: Entity) -> bool {
    mountable(world, e).is_some_and(|m| crate::vehicle::mount::mounted_on(world, m) == Some(player))
}

/// `BaseMountable.DismountAllPlayers` of the board's mountable.
fn dismount_all(world: &mut World, e: Entity) {
    if let Some(m) = mountable(world, e) {
        crate::vehicle::dismount::dismount_all_players(world, m);
    }
}

/// port: DartsGameBoard.RPC_StartSinglePlayerGame — the controller joins the starter
/// (`JoinGame` → `StartPreGame` → `StartGame`: in game at once).
#[crate::probe::hit]
pub fn start_single(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if controller(world, rpc.target).is_some() {
        return Ok(());
    }
    let mut player = PlayerData::default();
    player.join(ctx::userid(world, rpc.player));
    store(world, rpc.target, Some(Game { multi: false, state: State::InGame, active: 0, players: vec![player] }));
    new_turn(world, rpc.target);
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: DartsGameBoard.RPC_StartMultiplayerGame — `StartPreGame` with two empty seats.
#[crate::probe::hit]
pub fn start_multi(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if controller(world, rpc.target).is_some() {
        return Ok(());
    }
    let players = vec![PlayerData::default(); 2];
    store(world, rpc.target, Some(Game { multi: true, state: State::PreGame, active: 0, players }));
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: DartsGameBoard.RPC_EndGame → EndGame
#[crate::probe::hit]
pub fn end_game_rpc(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    end_game(world, rpc.target);
    Ok(())
}

/// port: DartsGameBoard.EndGame
#[crate::probe::hit]
pub fn end_game(world: &mut World, e: Entity) {
    if controller(world, e).is_none() {
        return;
    }
    dismount_all(world, e);
    new_turn(world, e);
    store(world, e, None);
    ctx::update(world, e);
}

/// port: DartsGameBoard.RPC_ReceiveDartThrow — the aim lands in the next dart sync var.
#[crate::probe::hit]
pub fn receive_throw(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let user = ctx::userid(world, rpc.player);
    let Some(g) = controller(world, e) else { return Ok(()) };
    if g.state != State::InGame || !g.players_turn(user) || !at_board(world, e, rpc.player) {
        return Ok(());
    }
    rpc.read().vector3().or_kick(rpc)?;
    if let Some(mut d) = world.get_mut::<Darts>(e) {
        d.last_used_dart = if d.last_used_dart >= 3 { 1 } else { d.last_used_dart + 1 };
    }
    Ok(())
}

/// port: DartsGameBoard.RPC_UpdateThrowTimer → ServerReceivedUpdatedTimer
#[crate::probe::hit]
pub fn update_throw_timer(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let taken = rpc.read().f32().or_kick(rpc)?;
    let user = ctx::userid(world, rpc.player);
    let Some(mut g) = controller(world, e) else { return Ok(()) };
    let allowed = g.in_game(user) && if g.multi { g.players_turn(user) } else { g.can_play(user) };
    if !allowed || !at_board(world, e, rpc.player) {
        return Ok(());
    }
    let i = g.active;
    g.players[i].time_taken += taken;
    store(world, e, Some(g));
    ctx::update(world, e);
    Ok(())
}

/// port: DartsGameBoard.RPC_ReceiveDartHit → ServerReceivedPlayerDartThrow (Single/Multiplayer).
/// With no controller vanilla throws (a kick); ours only lacks one when its game state drifted,
/// so it rejects instead.
#[crate::probe::hit]
pub fn receive_hit(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let mut r = rpc.read();
    let points = r.i32().or_kick(rpc)?;
    let modifier = r.i32().or_kick(rpc)?;
    let Some(mut g) = controller(world, e) else {
        rpc.reject("no game controller");
        return Ok(());
    };
    let user = ctx::userid(world, rpc.player);
    let allowed = if g.multi { g.state == State::InGame } else { g.in_game(user) };
    if !allowed || !g.can_play(user) || !at_board(world, e, rpc.player) {
        return Ok(());
    }
    if points == BULL_SCORE && modifier == 2 {
        ctx::rpc_group(world, e, "PlayBullseyeEffect", Args::new());
    }
    let i = g.active;
    let p = &mut g.players[i];
    p.thrown_this_turn += 1;
    p.thrown += 1;
    p.score_this_turn += points * modifier;
    let mut turn_over = p.thrown_this_turn == 3;
    let total = p.score + p.score_this_turn;
    let won = total == SCORE_TARGET && (modifier == 2 || !NEED_DOUBLE_TO_WIN);
    if won {
        p.score += p.score_this_turn;
        p.score_this_turn = 0;
        g.state = State::PostGame;
        store(world, e, Some(g));
        ctx::update(world, e);
        return Ok(());
    }
    let bust = total >= SCORE_TARGET || (total == SCORE_TARGET - 1 && NEED_DOUBLE_TO_WIN);
    if bust {
        p.score_this_turn = 0;
        turn_over = true;
    }
    if turn_over {
        p.score += p.score_this_turn;
        p.score_this_turn = 0;
        p.thrown_this_turn = 0;
        p.turn += 1;
        if g.multi {
            dismount_all(world, e);
            g.active = (g.active + 1) % 2;
        }
        new_turn(world, e);
    }
    store(world, e, Some(g));
    ctx::update(world, e);
    Ok(())
}
