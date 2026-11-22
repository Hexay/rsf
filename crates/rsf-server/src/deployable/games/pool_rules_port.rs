//! `PoolTableGameController`'s types, phrases, owner callbacks and ball rules. Breadth pass:
//! unwired. The table's calls back into its owner (`ClientRPC`, network updates, toasts) go
//! through [`PoolOwner`]; `owner.isServer` is always true here.

use super::pool_physics_port::Engine;

/// `PoolTableGameController.GameState`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum GameState {
    #[default]
    NotPlaying = 0,
    WaitingForShot = 1,
    BallsMoving = 2,
    GameOver = 3,
    WaitingForPlayers = 4,
}

impl GameState {
    pub fn from_i32(v: i32) -> GameState {
        match v {
            1 => GameState::WaitingForShot,
            2 => GameState::BallsMoving,
            3 => GameState::GameOver,
            4 => GameState::WaitingForPlayers,
            // TODO(exact): vanilla keeps any int; a loaded unknown state compares unequal to every name
            _ => GameState::NotPlaying,
        }
    }
}

/// `PoolTableGameController.BallGroup`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum BallGroup {
    #[default]
    None = 0,
    Solids = 1,
    Stripes = 2,
}

impl BallGroup {
    pub fn from_i32(v: i32) -> BallGroup {
        match v {
            1 => BallGroup::Solids,
            2 => BallGroup::Stripes,
            _ => BallGroup::None,
        }
    }
}

/// `GameTip.Styles` the controller uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastStyle {
    BlueNormal,
    RedNormal,
}

/// `Translate.Phrase` token.
pub type Phrase = &'static str;

pub const POTTED_YOU: Phrase = "pooltable.potted.you";
pub const POTTED_OPPONENT: Phrase = "pooltable.potted.opponent";
pub const POTTED_CUE_YOU: Phrase = "pooltable.potted.cue.you";
pub const POTTED_CUE_OPPONENT: Phrase = "pooltable.potted.cue.opponent";
pub const POTTED_WRONG_YOU: Phrase = "pooltable.potted.wrong.you";
pub const POTTED_WRONG_OPPONENT: Phrase = "pooltable.potted.wrong.opponent";
pub const SCRATCH_YOU: Phrase = "pooltable.scratch.you";
pub const SCRATCH_OPPONENT: Phrase = "pooltable.scratch.opponent";
pub const WIN_YOU: Phrase = "pooltable.win";
pub const LOSE_YOU: Phrase = "pooltable.lose";
pub const SOLO_WIN: Phrase = "pooltable.solo.win";
pub const YOUR_TURN: Phrase = "pooltable.turn.you";
pub const YOUR_TURN_GROUP: Phrase = "pooltable.turn.you.group";
pub const OPPONENT_TURN: Phrase = "pooltable.turn.opponent";
pub const JOINED_YOU: Phrase = "pooltable.join.you";
pub const JOINED_OTHER: Phrase = "pooltable.join.other";

pub const CUE_BALL_ID: i32 = 0;
pub const EIGHT_BALL_ID: i32 = 8;

/// A `ClientRPC(RpcTarget.NetworkGroup(..))` the controller sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolRpc {
    ClientOnGameStarted(u64, u64),
    ClientOnGameEnded(u64),
    ClientOnGroupsAssigned(i32, i32),
}

/// The owning `Pooltable` as the controller sees it.
pub trait PoolOwner {
    /// `Pooltable.show_tooltips`
    fn show_tooltips(&self) -> bool;
    /// `Pooltable.debug_pool`
    fn debug_pool(&self) -> bool;
    /// `owner.net.ID`
    fn net_id(&self) -> Option<u64>;
    /// `BasePlayer.FindByID(id)?.displayName`
    fn display_name(&self, userid: u64) -> Option<String>;
    /// `BasePlayer.FindByID(id).ShowToast(style, phrase, overlay: false, args)`; a missing player: nothing.
    fn show_toast(&mut self, userid: u64, style: ToastStyle, phrase: Phrase, args: &[String]);
    fn client_rpc(&mut self, rpc: PoolRpc);
    fn send_network_update(&mut self);
    fn send_network_update_immediate(&mut self);
    /// `Pooltable.PlayWinEffect`
    fn play_win_effect(&mut self);
    /// `Debug.Log`
    fn log(&mut self, line: String);
    /// `Pooltable.CueBallStartPosition` (pool_table_port::cue_ball_start_position).
    fn cue_ball_start_position(&self) -> super::pool_data_port::V2;
}

/// C# `bool.ToString()`.
pub(super) fn cs_bool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

/// port: PoolTableGameController.Toast — only with `show_tooltips`, to a non-zero id.
#[crate::probe::hit]
pub fn toast(owner: &mut dyn PoolOwner, player_id: u64, style: ToastStyle, phrase: Phrase, args: &[String]) {
    if owner.show_tooltips() && player_id != 0 {
        owner.show_toast(player_id, style, phrase, args);
    }
}

/// port: PoolTableGameController.GroupName — anything but Stripes is "Solids".
#[crate::probe::hit]
pub fn group_name(group: BallGroup) -> &'static str {
    if group != BallGroup::Stripes { "Solids" } else { "Stripes" }
}

/// port: PoolTableGameController.IsSolid
#[crate::probe::hit]
pub fn is_solid(ball_id: i32) -> bool {
    (1..=7).contains(&ball_id)
}

/// port: PoolTableGameController.IsStripe
#[crate::probe::hit]
pub fn is_stripe(ball_id: i32) -> bool {
    (9..=15).contains(&ball_id)
}

/// port: PoolTableGameController.IsEightBall
#[crate::probe::hit]
pub fn is_eight_ball(id: i32) -> bool {
    id == EIGHT_BALL_ID
}

/// port: PoolTableGameController.IsCueBall
#[crate::probe::hit]
pub fn is_cue_ball(id: i32) -> bool {
    id == CUE_BALL_ID
}

/// port: PoolTableGameController.GroupOf
#[crate::probe::hit]
pub fn group_of(ball_id: i32) -> BallGroup {
    if is_solid(ball_id) {
        BallGroup::Solids
    } else if is_stripe(ball_id) {
        BallGroup::Stripes
    } else {
        BallGroup::None
    }
}

/// port: PoolTableGameController.OpponentGroupOf
#[crate::probe::hit]
pub fn opponent_group_of(g: BallGroup) -> BallGroup {
    match g {
        BallGroup::Solids => BallGroup::Stripes,
        BallGroup::Stripes => BallGroup::Solids,
        BallGroup::None => BallGroup::None,
    }
}

/// port: PoolTableGameController.IsGroupCleared — every ball of the group pocketed
/// (`owner.IsBallPocketed`).
#[crate::probe::hit]
pub fn is_group_cleared(engine: Option<&Engine>, group: BallGroup) -> bool {
    let (lo, hi) = match group {
        BallGroup::None => return false,
        BallGroup::Solids => (1, 7),
        BallGroup::Stripes => (9, 15),
    };
    (lo..=hi).all(|i| super::pool_table_port::is_ball_pocketed(engine, i))
}
