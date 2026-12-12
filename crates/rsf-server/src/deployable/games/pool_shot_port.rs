//! `PoolTableGameController` shots: firing, pocketing, toasts and the 8-ball shot evaluation.
//! Breadth pass: unwired.

use super::pool_game_port::PoolTableGameController;
use super::pool_physics_port::Engine;
use super::pool_rules_port::*;

impl PoolTableGameController {
    /// port: PoolTableGameController.CanShoot
    #[crate::probe::hit]
    pub fn can_shoot(&self, owner: &mut dyn PoolOwner, player_id: u64) -> bool {
        let ok = self.state == GameState::WaitingForShot && self.current_player_id() == player_id;
        self.debug_log(owner, &format!("CanShoot player={player_id} result={}", cs_bool(ok)));
        ok
    }

    /// port: PoolTableGameController.OnShotFired
    #[crate::probe::hit]
    pub fn on_shot_fired(&mut self, owner: &mut dyn PoolOwner) {
        if self.state == GameState::WaitingForShot {
            self.pocketed_this_shot.clear();
            self.state = GameState::BallsMoving;
            self.shot_id = self.shot_id.wrapping_add(1);
            self.debug_log(owner, &format!("OnShotFired -> BallsMoving (shotId={})", self.shot_id));
        }
    }

    /// port: PoolTableGameController.OnBallPocketed
    #[crate::probe::hit]
    pub fn on_ball_pocketed(&mut self, owner: &mut dyn PoolOwner, engine: Option<&Engine>, ball_id: i32) {
        if self.state != GameState::BallsMoving {
            return;
        }
        self.pocketed_this_shot.push(ball_id);
        self.debug_log(owner, &format!("OnBallPocketed ball={ball_id}"));
        let shooter = self.pocket_toast_phrase(ball_id, true);
        let style = self.pocket_toast_style(engine, ball_id);
        let opponent = self.pocket_toast_phrase(ball_id, false);
        self.toast_shooter_opponent(owner, shooter, style, opponent, ToastStyle::RedNormal);
    }

    /// port: PoolTableGameController.OnBallsStopped
    #[crate::probe::hit]
    pub fn on_balls_stopped(&mut self, owner: &mut dyn PoolOwner, engine: Option<&mut Engine>) {
        if self.state == GameState::BallsMoving {
            self.debug_log(owner, "OnBallsStopped");
            self.evaluate_shot(owner, engine);
        }
    }

    /// port: PoolTableGameController.ToastShooterOpponent
    #[crate::probe::hit]
    pub fn toast_shooter_opponent(&self, owner: &mut dyn PoolOwner, shooter_phrase: Phrase, shooter_style: ToastStyle, opponent_phrase: Phrase, opponent_style: ToastStyle) {
        let shooter = self.player_ids[self.cur()];
        let opponent = self.player_ids[self.other()];
        toast(owner, shooter, shooter_style, shooter_phrase, &[]);
        if opponent != shooter {
            toast(owner, opponent, opponent_style, opponent_phrase, &[]);
        }
    }

    /// port: PoolTableGameController.PocketToastStyle
    #[crate::probe::hit]
    pub fn pocket_toast_style(&self, engine: Option<&Engine>, ball_id: i32) -> ToastStyle {
        if is_cue_ball(ball_id) {
            return ToastStyle::RedNormal;
        }
        let group = self.get_shot_player_group();
        if is_eight_ball(ball_id) {
            return if is_group_cleared(engine, group) { ToastStyle::BlueNormal } else { ToastStyle::RedNormal };
        }
        if group_of(ball_id) != group { ToastStyle::RedNormal } else { ToastStyle::BlueNormal }
    }

    /// port: PoolTableGameController.PocketToastPhrase
    #[crate::probe::hit]
    pub fn pocket_toast_phrase(&self, ball_id: i32, for_shooter: bool) -> Phrase {
        if is_cue_ball(ball_id) {
            return if for_shooter { POTTED_CUE_YOU } else { POTTED_CUE_OPPONENT };
        }
        let g = group_of(ball_id);
        if g != BallGroup::None && g != self.get_shot_player_group() {
            return if for_shooter { POTTED_WRONG_YOU } else { POTTED_WRONG_OPPONENT };
        }
        if for_shooter { POTTED_YOU } else { POTTED_OPPONENT }
    }

    /// port: PoolTableGameController.GetShotPlayerGroup — the shooter's group, or that of the
    /// first grouped ball pocketed this shot.
    #[crate::probe::hit]
    pub fn get_shot_player_group(&self) -> BallGroup {
        let g = self.player_groups[self.cur()];
        if g != BallGroup::None {
            return g;
        }
        self.pocketed_this_shot.iter().map(|&b| group_of(b)).find(|&g| g != BallGroup::None).unwrap_or(BallGroup::None)
    }

    /// port: PoolTableGameController.NotifyTurnStarted
    #[crate::probe::hit]
    pub fn notify_turn_started(&self, owner: &mut dyn PoolOwner) {
        let cur = self.player_ids[self.cur()];
        let other = self.player_ids[self.other()];
        let g = self.player_groups[self.cur()];
        if g == BallGroup::None {
            toast(owner, cur, ToastStyle::BlueNormal, YOUR_TURN, &[]);
        } else {
            toast(owner, cur, ToastStyle::BlueNormal, YOUR_TURN_GROUP, &[group_name(g).to_string()]);
        }
        if other != cur {
            toast(owner, other, ToastStyle::RedNormal, OPPONENT_TURN, &[]);
        }
    }

    /// port: PoolTableGameController.EvaluateShot — scratch (with the eight: a loss), the eight
    /// (a win only with the group cleared); the first grouped ball assigns groups; only own balls
    /// keep the turn.
    #[crate::probe::hit]
    pub fn evaluate_shot(&mut self, owner: &mut dyn PoolOwner, mut engine: Option<&mut Engine>) {
        self.debug_log(owner, "EvaluateShot begin");
        let cue = self.pocketed_this_shot.contains(&CUE_BALL_ID);
        let eight = self.pocketed_this_shot.contains(&EIGHT_BALL_ID);
        let cur = self.cur();
        if cue {
            if eight {
                self.debug_log(owner, "Foul: cue ball + eight ball pocketed -> opponent wins");
                self.end_game(owner, 1 - self.current_player_index);
                return;
            }
            let gc = super::pool_table_port::GcDebug { state: self.state, current_index: self.current_player_index, shot_id: self.shot_id };
            super::pool_table_port::respot_cue_ball_after_foul(engine.as_deref_mut(), owner, Some(gc));
            self.debug_log(owner, "Foul: cue ball pocketed -> respot + pass turn");
            self.toast_shooter_opponent(owner, SCRATCH_YOU, ToastStyle::RedNormal, SCRATCH_OPPONENT, ToastStyle::BlueNormal);
            self.pass_turn(owner);
            return;
        }
        if eight {
            if is_group_cleared(engine.as_deref(), self.player_groups[cur]) {
                self.debug_log(owner, "Eight ball pocketed legally -> current player wins");
                self.end_game(owner, self.current_player_index);
            } else {
                self.debug_log(owner, "Eight ball pocketed early -> opponent wins");
                self.end_game(owner, 1 - self.current_player_index);
            }
            return;
        }
        let mut own = false;
        let mut foreign = false;
        for item in self.pocketed_this_shot.clone() {
            if is_cue_ball(item) || is_eight_ball(item) {
                continue;
            }
            let g = group_of(item);
            if self.player_groups[cur] == BallGroup::None && g != BallGroup::None {
                self.player_groups[cur] = g;
                self.player_groups[1 - cur] = opponent_group_of(g);
                self.debug_log(owner, &format!("Groups assigned current={:?} opponent={:?} from ball={item}", self.player_groups[cur], self.player_groups[1 - cur]));
                owner.client_rpc(PoolRpc::ClientOnGroupsAssigned(self.player_groups[0] as i32, self.player_groups[1] as i32));
            }
            if g == self.player_groups[cur] {
                own = true;
            } else {
                foreign = true;
            }
        }
        if own && !foreign {
            self.debug_log(owner, "EvaluateShot result: keep turn");
            self.keep_turn(owner);
        } else {
            self.debug_log(owner, "EvaluateShot result: pass turn");
            self.pass_turn(owner);
        }
    }

    /// port: PoolTableGameController.PassTurn
    #[crate::probe::hit]
    pub fn pass_turn(&mut self, owner: &mut dyn PoolOwner) {
        self.current_player_index = 1 - self.current_player_index;
        self.state = GameState::WaitingForShot;
        owner.send_network_update_immediate();
        self.notify_turn_started(owner);
        self.debug_log(owner, "PassTurn");
    }

    /// port: PoolTableGameController.KeepTurn
    #[crate::probe::hit]
    pub fn keep_turn(&mut self, owner: &mut dyn PoolOwner) {
        self.state = GameState::WaitingForShot;
        owner.send_network_update_immediate();
        self.debug_log(owner, "KeepTurn");
    }
}
