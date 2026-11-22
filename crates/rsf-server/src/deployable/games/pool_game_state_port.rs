//! `PoolTableGameController` save/load and the debug state snapshot (split from pool_game_port for
//! size). Breadth pass: unwired.

use rsf_proto::generated::protobuf::Pooltable as ProtoPooltable;

use super::pool_game_port::PoolTableGameController;
use super::pool_rules_port::{BallGroup, GameState, PoolOwner, cs_bool};

impl PoolTableGameController {
    /// port: PoolTableGameController.Save
    #[crate::probe::hit]
    pub fn save(&self, proto: &mut ProtoPooltable) {
        proto.state = self.state as i32;
        proto.player1_id = self.player_ids[0];
        proto.player2_id = self.player_ids[1];
        proto.current_player = self.current_player_index;
        proto.player1_group = self.player_groups[0] as i32;
        proto.player2_group = self.player_groups[1] as i32;
        proto.is_solo_game = self.is_solo_game;
        proto.shot_id = self.shot_id;
    }

    /// port: PoolTableGameController.Load
    #[crate::probe::hit]
    pub fn load(&mut self, proto: Option<&ProtoPooltable>) {
        let Some(p) = proto else { return };
        self.state = GameState::from_i32(p.state);
        self.player_ids = [p.player1_id, p.player2_id];
        // TODO(exact): vanilla takes any int; an index outside 0..=1 throws at the next CurrentPlayerId
        self.current_player_index = p.current_player.clamp(0, 1);
        self.player_groups = [BallGroup::from_i32(p.player1_group), BallGroup::from_i32(p.player2_group)];
        self.is_solo_game = p.is_solo_game;
        self.shot_id = p.shot_id;
    }

    /// port: PoolTableGameController.DebugLog — only with `Pooltable.debug_pool`.
    #[crate::probe::hit]
    pub fn debug_log(&self, owner: &mut dyn PoolOwner, message: &str) {
        if owner.debug_pool() {
            let snap = self.build_state_snapshot(owner);
            owner.log(format!("[PoolTable][GC] {message} | {snap}"));
        }
    }

    /// port: PoolTableGameController.BuildStateSnapshot — enum names via `Debug` (the same identifiers).
    #[crate::probe::hit]
    pub fn build_state_snapshot(&self, owner: &dyn PoolOwner) -> String {
        let table = owner.net_id().map_or_else(|| "n/a".to_string(), |id| id.to_string());
        format!(
            "table={table} state={:?} currentIndex={} currentPlayer={} p1={}({:?}) p2={}({:?}) solo={} pocketedThisShot=[{}]",
            self.state,
            self.current_player_index,
            self.current_player_id(),
            self.player_ids[0],
            self.player_groups[0],
            self.player_ids[1],
            self.player_groups[1],
            cs_bool(self.is_solo_game),
            self.get_pocketed_shot_balls()
        )
    }

    /// port: PoolTableGameController.GetPocketedShotBalls
    #[crate::probe::hit]
    pub fn get_pocketed_shot_balls(&self) -> String {
        if self.pocketed_this_shot.is_empty() {
            return "-".to_string();
        }
        self.pocketed_this_shot.iter().map(i32::to_string).collect::<Vec<_>>().join(",")
    }
}
