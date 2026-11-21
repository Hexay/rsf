//! `SimpleShark`'s two `SimpleState`s: patrol the ring (`IdleState`, weight 1) and harry the
//! target (`AttackState`, weight 10 while it can bite). Their `State_Exit` and `CanInterrupt`
//! are the base's (nothing / true).

use super::shark::{SharkEnv, SharkState, SimpleShark};
use super::shark_motion::{direction, distance};
use crate::math;

impl SimpleShark {
    /// port: SimpleShark+IdleState.State_Weight
    /// port: SimpleShark+AttackState.State_Weight
    pub(super) fn state_weight(&self, env: &mut impl SharkEnv, s: SharkState) -> f32 {
        match s {
            SharkState::Idle => 1.0,
            SharkState::Attack if !self.has_target(env) || !self.can_attack(env) => 0.0,
            SharkState::Attack => 10.0,
        }
    }

    /// port: SimpleShark+IdleState.State_Enter
    /// port: SimpleShark+AttackState.State_Enter
    pub(super) fn state_enter(&mut self, env: &mut impl SharkEnv, s: SharkState) {
        if s == SharkState::Idle {
            let pos = env.position();
            let mut best = f32::INFINITY;
            let mut idx = 0;
            for (i, p) in self.patrol_path.iter().enumerate() {
                let d = distance(*p, pos);
                if d < best {
                    idx = i;
                    best = d;
                }
            }
            self.patrol_target_index = idx;
        }
        self.state_enter_time[s as usize] = env.realtime();
    }

    /// port: SimpleShark+IdleState.State_Think
    pub(super) fn idle_think(&mut self, env: &mut impl SharkEnv) {
        let pos = env.position();
        if distance(self.patrol_path[self.patrol_target_index], pos) < self.stopping_distance {
            self.patrol_target_index += 1;
            if self.patrol_target_index >= self.patrol_path.len() {
                self.patrol_target_index = 0;
            }
        }
        if self.time_since_attacked(env) >= 120.0 && env.health_fraction() < 1.0 {
            env.restore_health();
        }
        self.destination = self.water_clamp(env, self.patrol_path[self.patrol_target_index]);
    }

    /// port: SimpleShark.DoAttack
    fn do_attack(&mut self, env: &mut impl SharkEnv) {
        let Some((t, _)) = self.live_target(env) else { return };
        let amount = env.draw_range("SimpleShark.DoAttack", 30.0, 70.0);
        env.bite(t, amount);
        let c = env.player_center_point(t);
        let pos = self.water_clamp(env, c);
        env.blood_cloud(pos);
        self.next_attack_time = env.realtime() + self.attack_cooldown;
    }

    /// port: SimpleShark+AttackState.State_Think
    pub(super) fn attack_think(&mut self, env: &mut impl SharkEnv) {
        if self.live_target(env).is_none() {
            return;
        }
        let in_state = env.realtime() - self.state_enter_time[SharkState::Attack as usize];
        if in_state >= 10.0 {
            self.next_attack_time = env.realtime() + 4.0;
            self.startle(env);
            return;
        }
        if self.can_attack(env) {
            self.startle(env);
        }
        let pos = env.position();
        let Some((_, eyes)) = self.live_target(env) else { return };
        let d = distance(eyes, pos);
        let near = d < 4.0;
        if self.can_attack(env) && d <= 2.0 {
            self.do_attack(env);
        }
        if !near {
            // TODO(exact): a target Unity-null after the bite would throw here in vanilla.
            let Some((_, eyes)) = self.live_target(env) else { return };
            let v = direction(eyes, env.position());
            let p = math::add(eyes, [v[0] * 10.0, v[1] * 10.0, v[2] * 10.0]);
            self.destination = self.water_clamp(env, p);
        }
    }
}
