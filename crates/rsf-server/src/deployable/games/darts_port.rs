//! `DartsGameBoard` state: game type, mountable link, leaderboard save/load, sync-var flags and
//! board geometry. The live RPC path is darts.rs. Breadth pass: unwired.

use rsf_physics::Vec3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{DartsGame, DartsGameLeaderboard, DartsGameLeaderboardDartsGameLeaderboardEntry as LeaderboardEntry};

/// `DartsGameBoard.GameType`
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum GameType {
    #[default]
    None = 0,
    SinglePlayer = 1,
    Multiplayer = 2,
}

/// `DartsGameBoard`'s server fields (board geometry are prefab values).
#[derive(Debug, Clone, Default)]
pub struct DartsBoardState {
    pub game_type: GameType,
    /// `mountableRef.uid`
    pub mountable_uid: u64,
    pub leaderboard: Option<Vec<LeaderboardEntry>>,
    /// `__sync_dartPosition0..2`
    pub dart_positions: [Vec3; 3],
}

/// `DartsGameBoard.ScoreSlices`, clockwise from the board's angle offset.
pub const SCORE_SLICES: [i32; 20] = [6, 13, 4, 18, 1, 20, 5, 12, 9, 14, 11, 8, 16, 7, 19, 3, 17, 2, 15, 10];
pub const BULL_SCORE: i32 = 25;

/// port: DartsGameBoard.get_gameType
#[crate::probe::hit]
pub fn get_game_type(s: &DartsBoardState) -> GameType {
    s.game_type
}

/// port: DartsGameBoard.get_isPlaying
#[crate::probe::hit]
pub fn is_playing(s: &DartsBoardState) -> bool {
    s.game_type > GameType::None
}

/// port: DartsGameBoard.get_isSinglePlayer
#[crate::probe::hit]
pub fn is_single_player(s: &DartsBoardState) -> bool {
    s.game_type == GameType::SinglePlayer
}

/// port: DartsGameBoard.get_isMultiPlayer
#[crate::probe::hit]
pub fn is_multi_player(s: &DartsBoardState) -> bool {
    s.game_type == GameType::Multiplayer
}

/// port: DartsGameBoard.get_RadiusWithoutBands
#[crate::probe::hit]
pub fn radius_without_bands(radius: f32, bull_radius: f32, band_size: f32) -> f32 {
    (f64::from(radius) - f64::from(bull_radius) - f64::from(band_size) * 2.0) as f32
}

/// port: DartsGameBoard.get_EmptySpaceLength
#[crate::probe::hit]
pub fn empty_space_length(radius: f32, bull_radius: f32, band_size: f32) -> f32 {
    radius_without_bands(radius, bull_radius, band_size) / 2.0
}

/// port: DartsGameBoard.get_reticleSpawnPointRadius
#[crate::probe::hit]
pub fn reticle_spawn_point_radius(radius: f32, offset_convar: f32) -> f32 {
    radius + offset_convar
}

/// port: DartsGameBoard.OnChildAdded (after base) — a `DartsGameMountable` child becomes the board's mountable.
#[crate::probe::hit]
pub fn on_child_added(s: &mut DartsBoardState, child_uid: u64, child_is_mountable: bool) {
    if child_is_mountable {
        s.mountable_uid = child_uid;
    }
}

/// port: DartsGameBoard.Save (after base) — the leaderboard (non-null entries) whenever kept; the
/// game for the network only (`controller_save` is `GameController?.Save`; none leaves state 0).
#[crate::probe::hit]
pub fn save(s: &DartsBoardState, for_disk: bool, controller_save: Option<&dyn Fn(&mut DartsGame)>) -> (Option<DartsGameLeaderboard>, Option<DartsGame>) {
    let board = s.leaderboard.as_ref().map(|l| DartsGameLeaderboard { entries: l.clone() });
    if for_disk {
        return (board, None);
    }
    let mut g = DartsGame { mountable_id: NetworkableId(s.mountable_uid), players: Vec::new(), game_type: s.game_type as i32, ..Default::default() };
    match controller_save {
        Some(f) => f(&mut g),
        None => g.state = 0,
    }
    (board, Some(g))
}

/// port: DartsGameBoard.Load (after base) — a saved leaderboard replaces ours.
#[crate::probe::hit]
pub fn load(s: &mut DartsBoardState, board: Option<&DartsGameLeaderboard>) {
    let Some(b) = board else { return };
    s.leaderboard = Some(b.entries.clone());
}

/// port: DartsGameBoard.AutoSaveSyncVars — always.
#[crate::probe::hit]
pub fn auto_save_sync_vars() -> bool {
    true
}

/// port: DartsGameBoard.AutoLoadSyncVars — always.
#[crate::probe::hit]
pub fn auto_load_sync_vars() -> bool {
    true
}

/// port: DartsGameBoard.ResetSyncVars (after base) — dart positions zeroed.
#[crate::probe::hit]
pub fn reset_sync_vars(s: &mut DartsBoardState) {
    s.dart_positions = [Vec3::ZERO; 3];
}
