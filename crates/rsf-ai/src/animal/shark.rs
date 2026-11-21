//! `SimpleShark`: a two-state (patrol / attack) water predator thinking every `Update` while a
//! player is within 100 m. Steering is in [`super::shark_motion`].

use super::shark_motion::distance;
use crate::math::V3;

/// `BaseEntity.Flags.Open` (the shark's "attacking" look).
pub const OPEN: u32 = 0x8;

pub use super::shark_env::{CastHit, SharkConvars, SharkEnv};

/// `SimpleShark.states` (`IdleState`, `AttackState`) by index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharkState {
    Idle,
    Attack,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimpleShark {
    pub destination: V3,
    pub min_speed: f32,
    pub max_speed: f32,
    pub min_turn_speed: f32,
    pub max_turn_speed: f32,
    pub attack_cooldown: f32,
    pub aggro_range: f32,
    pub obstacle_detection_radius: f32,
    pub stopping_distance: f32,
    pub current_speed: f32,
    pub last_startle_time: f32,
    pub startle_duration: f32,
    /// `states != null` (set by `Init`).
    pub has_states: bool,
    pub current_state: Option<SharkState>,
    /// `SimpleState.stateEnterTime` per state.
    pub state_enter_time: [f32; 2],
    pub patrol_target_index: usize,
    pub sleeping: bool,
    pub patrol_path: Vec<V3>,
    pub target: Option<u64>,
    pub last_seen_target_time: f32,
    pub next_target_search_time: f32,
    pub min_floor_dist: f32,
    pub min_surface_dist: f32,
    pub last_time_attacked: f32,
    pub next_attack_time: f32,
    pub cached_obstacle_normal: V3,
    pub cached_obstacle_distance: f32,
    pub obstacle_avoidance_scale: f32,
    pub obstacle_detection_range: f32,
    pub time_since_last_obstacle_check: f32,
}

impl Default for SimpleShark {
    fn default() -> Self {
        Self {
            destination: [0.0; 3],
            min_speed: 0.0,
            max_speed: 0.0,
            min_turn_speed: 0.25,
            max_turn_speed: 2.0,
            attack_cooldown: 7.0,
            aggro_range: 15.0,
            obstacle_detection_radius: 1.0,
            stopping_distance: 3.0,
            current_speed: 0.0,
            last_startle_time: 0.0,
            startle_duration: 1.0,
            has_states: false,
            current_state: None,
            state_enter_time: [0.0; 2],
            patrol_target_index: 0,
            sleeping: false,
            patrol_path: Vec::new(),
            target: None,
            last_seen_target_time: 0.0,
            next_target_search_time: 0.0,
            min_floor_dist: 2.0,
            min_surface_dist: 1.0,
            last_time_attacked: 0.0,
            next_attack_time: 0.0,
            cached_obstacle_normal: [0.0; 3],
            cached_obstacle_distance: 0.0,
            obstacle_avoidance_scale: 0.0,
            obstacle_detection_range: 5.0,
            time_since_last_obstacle_check: 0.0,
        }
    }
}

/// port: SimpleShark.get_IsNpc
pub fn is_npc() -> bool {
    true
}

impl SimpleShark {
    /// The live target (`target != null`).
    pub(super) fn live_target(&self, env: &mut impl SharkEnv) -> Option<(u64, V3)> {
        let t = self.target?;
        env.player_eyes(t).map(|e| (t, e))
    }

    /// port: SimpleShark.HasTarget
    pub fn has_target(&self, env: &mut impl SharkEnv) -> bool {
        self.live_target(env).is_some()
    }

    /// port: SimpleShark.CanAttack
    pub fn can_attack(&self, env: &impl SharkEnv) -> bool {
        env.realtime() > self.next_attack_time
    }

    /// port: SimpleShark.Startle
    pub(super) fn startle(&mut self, env: &impl SharkEnv) {
        self.last_startle_time = env.realtime();
    }

    /// port: SimpleShark.IsStartled
    pub fn is_startled(&self, env: &impl SharkEnv) -> bool {
        f64::from(self.last_startle_time) + f64::from(self.startle_duration) > f64::from(env.realtime())
    }

    /// port: SimpleShark.TimeSinceAttacked
    pub fn time_since_attacked(&self, env: &impl SharkEnv) -> f32 {
        env.realtime() - self.last_time_attacked
    }

    /// port: SimpleShark.ClearTarget
    fn clear_target(&mut self) {
        self.target = None;
        self.last_seen_target_time = 0.0;
    }

    /// port: SimpleShark.ServerInit — after `base.ServerInit()`.
    pub fn server_init(&mut self, env: &mut impl SharkEnv) {
        if env.convars().disable {
            env.invoke_kill(0.01);
            return;
        }
        let p = env.position();
        let p = self.water_clamp(env, p);
        env.set_position(p);
        self.init(env);
        env.invoke_sleep_checks();
    }

    /// port: SimpleShark.CheckSleepState
    pub fn check_sleep_state(&mut self, env: &mut impl SharkEnv) {
        let p = env.position();
        self.sleeping = !env.has_close_connections(p, 100.0);
    }

    /// port: SimpleShark.Init
    pub fn init(&mut self, env: &mut impl SharkEnv) {
        let p = env.position();
        self.generate_idle_points_shrinkwrap(env, p, 20.0, 2.0, 3.0);
        self.has_states = true;
        env.set_position(self.patrol_path[0]);
    }

    /// port: SimpleShark.OnAttacked — after `base.OnAttacked(info)`.
    pub fn on_attacked(&mut self, env: &mut impl SharkEnv, damage_total: f32, initiator_player: Option<u64>) {
        self.last_time_attacked = env.realtime();
        if damage_total > 20.0 {
            self.startle(env);
        }
        if let Some(p) = initiator_player
            && !self.has_target(env)
            && env.valid_target(p)
        {
            self.target = Some(p);
            self.last_seen_target_time = env.realtime();
        }
    }

    /// port: SimpleShark.UpdateTarget
    pub(super) fn update_target(&mut self, env: &mut impl SharkEnv) {
        if let Some((t, eyes)) = self.live_target(env) {
            let pos = env.position();
            let far = distance(eyes, pos) > self.aggro_range * 2.0;
            let stale = f64::from(env.realtime()) > f64::from(self.last_seen_target_time) + 4.0;
            if !env.valid_target(t) || far || stale {
                self.clear_target();
            } else {
                self.last_seen_target_time = env.realtime();
            }
        }
        if env.realtime() < self.next_target_search_time || self.has_target(env) {
            return;
        }
        self.next_target_search_time = env.realtime() + 1.0;
        let pos = env.position();
        if !env.has_close_connections(pos, self.aggro_range) {
            return;
        }
        for (p, is_client) in env.players_in_sphere_fast(pos, self.aggro_range) {
            if !is_client && env.valid_target(p) {
                self.target = Some(p);
                self.last_seen_target_time = env.realtime();
                break;
            }
        }
    }

    /// port: SimpleShark.Think
    pub fn think(&mut self, env: &mut impl SharkEnv, delta: f32) {
        if !self.has_states {
            return;
        }
        if env.convars().disable {
            if !env.is_invoking_kill() {
                env.invoke_kill(0.01);
            }
            return;
        }
        if self.sleeping {
            return;
        }
        let mut pick = SharkState::Idle;
        let mut best = -1.0f32;
        for s in [SharkState::Idle, SharkState::Attack] {
            let w = self.state_weight(env, s);
            if w > best {
                pick = s;
                best = w;
            }
        }
        // Both states' CanInterrupt is true and their State_Exit does nothing.
        if self.current_state != Some(pick) {
            self.state_enter(env, pick);
            self.current_state = Some(pick);
        }
        self.update_target(env);
        match self.current_state {
            Some(SharkState::Attack) => self.attack_think(env),
            _ => self.idle_think(env),
        }
        self.update_obstacle_avoidance(env, delta);
        self.update_direction(env, delta);
        self.update_speed(env, delta);
        self.update_position(env, delta);
        let open = self.has_target(env) && self.can_attack(env);
        env.set_flag_networked(OPEN, open);
    }

    /// port: SimpleShark.Update
    pub fn update(&mut self, env: &mut impl SharkEnv) {
        if env.is_server() {
            let dt = env.delta_time();
            self.think(env, dt);
        }
    }
}
