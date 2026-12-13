//! `PoolTableGameController`: state, seating and game start/end. Shots are pool_shot_port; save,
//! load and the debug snapshot pool_game_state_port; types and owner callbacks pool_rules_port.
//! Breadth pass: unwired.

use super::pool_rules_port::{BallGroup, GameState, JOINED_OTHER, JOINED_YOU, LOSE_YOU, PoolOwner, PoolRpc, SOLO_WIN, ToastStyle, WIN_YOU, cs_bool, group_name, toast};

/// `PoolTableGameController`
#[derive(Debug, Clone, Default)]
pub struct PoolTableGameController {
    pub(super) player_ids: [u64; 2],
    pub(super) player_groups: [BallGroup; 2],
    pub(super) current_player_index: i32,
    pub(super) pocketed_this_shot: Vec<i32>,
    pub(super) state: GameState,
    pub(super) shot_id: u32,
    pub(super) is_solo_game: bool,
}

impl crate::vector::Leaf for GameState {
    fn to_v(&self, _: &crate::vector::World) -> crate::probe::V {
        crate::probe::V::from(*self as i32)
    }
    fn from_json(v: &crate::vector::Json, _: &crate::vector::World) -> Result<Self, String> {
        use GameState::*;
        let all = [NotPlaying, WaitingForShot, BallsMoving, GameOver, WaitingForPlayers];
        all.into_iter().find(|s| v.as_i64() == Some(i64::from(*s as i32))).ok_or_else(|| format!("not a GameState: {v}"))
    }
}

crate::by_value!(PoolTableGameController, Self::default(), { state => "<State>k__BackingField" });

#[crate::probe::methods]
impl PoolTableGameController {
    /// `new PoolTableGameController(owner)`: logs "Created controller".
    pub fn new(owner: &mut dyn PoolOwner) -> Self {
        let c = PoolTableGameController::default();
        c.debug_log(owner, "Created controller");
        c
    }

    pub(super) fn cur(&self) -> usize {
        self.current_player_index as usize
    }

    pub(super) fn other(&self) -> usize {
        (1 - self.current_player_index) as usize
    }

    /// port: PoolTableGameController.get_State
    #[crate::probe::hit]
    pub fn state(&self) -> GameState {
        self.state
    }

    /// port: PoolTableGameController.get_ShotId
    #[crate::probe::hit]
    pub fn shot_id(&self) -> u32 {
        self.shot_id
    }

    /// port: PoolTableGameController.get_HasGame
    #[crate::probe::hit]
    pub fn has_game(&self) -> bool {
        self.state != GameState::NotPlaying
    }

    /// port: PoolTableGameController.get_CurrentIndex
    #[crate::probe::hit]
    pub fn current_index(&self) -> i32 {
        self.current_player_index
    }

    /// port: PoolTableGameController.get_IsSoloGame
    #[crate::probe::hit]
    pub fn is_solo_game(&self) -> bool {
        self.is_solo_game
    }

    /// port: PoolTableGameController.get_CurrentPlayerId
    #[crate::probe::hit]
    pub fn current_player_id(&self) -> u64 {
        self.player_ids[self.cur()]
    }

    /// port: PoolTableGameController.PlayerId
    #[crate::probe::hit]
    pub fn player_id(&self, index: usize) -> u64 {
        self.player_ids[index]
    }

    /// port: PoolTableGameController.PlayerGroup
    #[crate::probe::hit]
    pub fn player_group(&self, index: usize) -> BallGroup {
        self.player_groups[index]
    }

    /// port: PoolTableGameController.Finalize — frees `pocketedThisShot`.
    #[crate::probe::hit]
    pub fn finalize(&mut self) {
        self.pocketed_this_shot.clear();
    }

    /// port: PoolTableGameController.StartNewGame — a solo game seats the host twice.
    #[crate::probe::hit]
    pub fn start_new_game(&mut self, owner: &mut dyn PoolOwner, host_id: u64, solo: bool) {
        if host_id != 0 && !self.has_game() {
            self.player_ids[0] = host_id;
            self.player_ids[1] = if solo { host_id } else { 0 };
            self.is_solo_game = solo;
            self.start_game(owner, !solo);
            self.announce_join(owner, 0);
            self.debug_log(owner, &format!("StartNewGame host={host_id} solo={}", cs_bool(solo)));
        }
    }

    /// port: PoolTableGameController.CanJoinAsSecondPlayer
    #[crate::probe::hit]
    pub fn can_join_as_second_player(&self, player_id: u64) -> bool {
        self.state == GameState::WaitingForPlayers && player_id != 0 && player_id != self.player_ids[0] && self.player_ids[1] == 0
    }

    /// port: PoolTableGameController.AddSecondPlayer
    #[crate::probe::hit]
    pub fn add_second_player(&mut self, owner: &mut dyn PoolOwner, player_id: u64) -> bool {
        if !self.can_join_as_second_player(player_id) {
            return false;
        }
        self.player_ids[1] = player_id;
        self.is_solo_game = false;
        self.state = GameState::WaitingForShot;
        self.current_player_index = 0;
        self.announce_join(owner, 1);
        owner.client_rpc(PoolRpc::ClientOnGameStarted(self.player_ids[0], self.player_ids[1]));
        owner.send_network_update_immediate();
        self.notify_turn_started(owner);
        self.debug_log(owner, &format!("AddSecondPlayer player={player_id} -> begin play"));
        true
    }

    /// port: PoolTableGameController.OnPlayerJoined — the first player starts a game; later only
    /// the empty current seat can be taken.
    #[crate::probe::hit]
    pub fn on_player_joined(&mut self, owner: &mut dyn PoolOwner, player_id: u64) -> bool {
        if player_id == 0 {
            return false;
        }
        self.debug_log(owner, &format!("OnPlayerJoined player={player_id}"));
        if !self.has_game() {
            self.player_ids = [player_id, 0];
            self.is_solo_game = false;
            self.start_game(owner, false);
            self.announce_join(owner, 0);
            self.debug_log(owner, &format!("Player 1 joined player={player_id}"));
            return true;
        }
        let n = self.cur();
        if self.player_ids[n] == player_id {
            return true;
        }
        if self.player_ids[n] == 0 {
            self.player_ids[n] = player_id;
            self.is_solo_game = self.player_ids[1 - n] == player_id;
            owner.send_network_update();
            self.announce_join(owner, n);
            self.debug_log(owner, &format!("Player {} joined player={player_id}", n + 1));
            return true;
        }
        self.debug_log(owner, &format!("Join rejected player={player_id} (not their turn)"));
        false
    }

    /// port: PoolTableGameController.OnPlayerLeft — the first matching seat empties; a running
    /// game ends with no winner.
    #[crate::probe::hit]
    pub fn on_player_left(&mut self, owner: &mut dyn PoolOwner, player_id: u64) {
        self.debug_log(owner, &format!("OnPlayerLeft player={player_id}"));
        let Some(i) = self.player_ids.iter().position(|&p| p == player_id) else { return };
        self.player_ids[i] = 0;
        if self.has_game() {
            self.end_game(owner, -1);
        } else {
            owner.send_network_update();
        }
        self.debug_log(owner, &format!("Player removed from slot={i}"));
    }

    /// port: PoolTableGameController.AnnounceJoin
    #[crate::probe::hit]
    pub fn announce_join(&self, owner: &mut dyn PoolOwner, slot: usize) {
        let joined = self.player_ids[slot];
        if joined == 0 {
            return;
        }
        let label = if slot == 0 { "Player 1" } else { "Player 2" };
        toast(owner, joined, ToastStyle::BlueNormal, JOINED_YOU, &[label.to_string()]);
        let other = self.player_ids[1 - slot];
        if other != 0 && other != joined {
            let name = owner.display_name(joined).unwrap_or_else(|| label.to_string());
            toast(owner, other, ToastStyle::BlueNormal, JOINED_OTHER, &[name, label.to_string()]);
        }
    }

    /// port: PoolTableGameController.ResetToInitialState
    #[crate::probe::hit]
    pub fn reset_to_initial_state(&mut self, owner: &mut dyn PoolOwner) {
        self.state = GameState::NotPlaying;
        self.player_ids = [0, 0];
        self.player_groups = [BallGroup::None; 2];
        self.current_player_index = 0;
        self.is_solo_game = false;
        self.shot_id = 0;
        self.pocketed_this_shot.clear();
        self.debug_log(owner, "ResetToInitialState");
    }

    /// port: PoolTableGameController.StartGame
    #[crate::probe::hit]
    pub fn start_game(&mut self, owner: &mut dyn PoolOwner, waiting_for_players: bool) {
        self.player_groups = [BallGroup::None; 2];
        self.current_player_index = 0;
        self.shot_id = 0;
        self.state = if waiting_for_players { GameState::WaitingForPlayers } else { GameState::WaitingForShot };
        self.pocketed_this_shot.clear();
        owner.client_rpc(PoolRpc::ClientOnGameStarted(self.player_ids[0], self.player_ids[1]));
        owner.send_network_update_immediate();
        if !waiting_for_players {
            self.notify_turn_started(owner);
        }
        self.debug_log(owner, &format!("StartGame waitingForPlayers={}", cs_bool(waiting_for_players)));
    }

    /// port: PoolTableGameController.EndGame — `winner_index` -1: nobody.
    #[crate::probe::hit]
    pub fn end_game(&mut self, owner: &mut dyn PoolOwner, winner_index: i32) {
        self.state = GameState::GameOver;
        let winner = if winner_index >= 0 { self.player_ids[winner_index as usize] } else { 0 };
        owner.send_network_update_immediate();
        owner.client_rpc(PoolRpc::ClientOnGameEnded(winner));
        if winner_index >= 0 {
            let w = winner_index as usize;
            owner.play_win_effect();
            if self.is_solo_game {
                toast(owner, self.player_ids[w], ToastStyle::BlueNormal, SOLO_WIN, &[group_name(self.player_groups[w]).to_string()]);
            } else {
                toast(owner, self.player_ids[w], ToastStyle::BlueNormal, WIN_YOU, &[]);
                toast(owner, self.player_ids[1 - w], ToastStyle::RedNormal, LOSE_YOU, &[]);
            }
        }
        self.debug_log(owner, &format!("EndGame winnerIndex={winner_index} winnerId={winner}"));
    }

    /// port: PoolTableGameController.CanMount — only while waiting for a shot, into the current
    /// seat (or an empty one).
    #[crate::probe::hit]
    pub fn can_mount(&self, player_id: u64) -> bool {
        if player_id == 0 || !self.has_game() || self.state == GameState::WaitingForPlayers || self.state != GameState::WaitingForShot {
            return false;
        }
        self.player_ids[self.cur()] == 0 || self.current_player_id() == player_id
    }

    /// port: PoolTableGameController.IsParticipant
    #[crate::probe::hit]
    pub fn is_participant(&self, player_id: u64) -> bool {
        player_id != 0 && (self.player_ids[0] == player_id || self.player_ids[1] == player_id)
    }
}
