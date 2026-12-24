//! Wolf, tiger and croc states built on the shared ones: `State_FastSneak`, `State_DeadlyAttack`,
//! `State_WolfHurt`, `State_Bark`, `State_Howl`, `State_CrocTurn`, `State_CrocIntimidate`.

use super::anim::PlayAnimation;
use super::attack::Attack;
use super::circle::CircleDynamic;
use super::croc::CrocEnv;
use super::react::Hurt;
use super::AnimEnv;
use crate::fsm::Status;
use crate::math;

pub trait PredatorEnv: CrocEnv {
    fn set_agent_speed(&mut self, s: f32);
    fn set_deceleration(&mut self, d: f32);
    fn ducked(&self, player: u64) -> bool;
    fn estimated_speed(&self, player: u64) -> f32;
    /// `baseProtection.Get(type)` and `health` of a combat entity.
    fn base_protection(&self, id: u64, damage_type: i32) -> f32;
    fn target_health(&self, id: u64) -> f32;
    fn client_rpc(&mut self, name: &'static str);
    fn log_warning(&mut self, msg: String);
    /// `Senses.GetInitialAllies`.
    fn initial_allies(&mut self) -> Vec<u64>;
    fn ally_blackboard_add(&mut self, ally: u64, key: &'static str);
    /// `Owner.Invoke(() => ally.GetComponent<Wolf2FSM>().<action>(target), delay)`; Intimidate is direct (`delay` None).
    fn ally_call(&mut self, ally: u64, action: &'static str, target: u64, delay: Option<f32>);
    /// `Agent.CanReach(p, updateLastValidPath)`.
    fn can_reach(&mut self, p: [f32; 3], update_last_valid_path: bool) -> bool;
    /// `Animation.length` of a clip.
    fn clip_length(&self, clip: Option<&str>) -> f32;
}

/// `State_FastSneak`: `State_CircleDynamic` with fixed speeds against players.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FastSneak {
    pub circle: CircleDynamic,
}

impl FastSneak {
    /// port: Rust.Ai.Gen2.State_FastSneak.OnStateEnter
    pub fn enter(&mut self, e: &mut impl PredatorEnv, payload_entity: Option<u64>) -> Status {
        e.set_deceleration(10.0);
        self.circle.enter(e, payload_entity)
    }

    pub fn update(&mut self, e: &mut impl PredatorEnv) -> Status {
        self.circle.update_with(e, |c, e, t, d, n| set_speed(c, e, t, d, n))
    }
}

/// port: Rust.Ai.Gen2.State_FastSneak.SetSpeed
fn set_speed(c: &CircleDynamic, e: &mut impl PredatorEnv, target: u64, dist: f32, normalized: f32) {
    if !e.non_npc_player(target) {
        return c.set_speed(e, dist, normalized);
    }
    let s = if dist > 50.0 {
        8.25
    } else if e.sprinting(target) && dist < 20.0 {
        6.875
    } else if e.sprinting(target) {
        8.25
    } else if e.ducked(target) || e.estimated_speed(target) < 0.1 {
        1.7
    } else {
        3.5
    };
    e.set_agent_speed(s);
}

/// port: Rust.Ai.Gen2.State_DeadlyAttack.DoDamage
/// One-shot protection: an unarmoured player at ≥30 hp is left on 1 hp-equivalent.
pub fn deadly_attack_do_damage(a: &Attack, e: &mut impl PredatorEnv) {
    let Some(t) = e.find_target().filter(|&t| e.is_combat_entity(t)) else { return };
    let mut amount = a.damage;
    if e.non_npc_player(t) {
        let w = f64::from;
        let prot = e.base_protection(t, a.damage_type);
        // Mono: each float local is one wide expression, narrowed at the store
        let scale = ((1.0 - w(prot)) * w(1.2)) as f32;
        let dealt = a.damage * scale;
        let hp = e.target_health(t);
        if prot == 0.0 && hp >= 30.0 && dealt > hp {
            amount = ((w(hp) - 1.0) * (1.0 / w(scale))) as f32;
        }
    }
    e.on_attacked(t, amount, a.damage_type);
    e.client_rpc("RPC_PlayNPCAttackImpactSound");
    if e.non_npc_player(t) {
        let v = deadly_push(e.owner_position(), e.owner_right(), e.owner_forward(), e.position(t));
        e.do_push(t, v);
    }
}

/// `State_DeadlyAttack.DoDamage`'s `DoPush` force: 15 m/s forward, 15 to the target's side, 3 up.
pub fn deadly_push(me: math::V3, right: math::V3, fwd: math::V3, target: math::V3) -> math::V3 {
    let side = if math::dot(right, math::normalize_xz(math::sub(target, me))) > 0.0 { right } else { right.map(|x| -x) };
    math::add(math::add(fwd.map(|x| x * 15.0), side.map(|x| x * 15.0)), [0.0, 3.0, 0.0])
}

/// port: Rust.Ai.Gen2.State_WolfHurt.OnStateEnter
pub fn wolf_hurt_enter(h: &mut Hurt, e: &mut (impl PredatorEnv + AnimEnv), hit: Option<&super::react::Hit>, name: &str) -> Status {
    let r = h.enter(e, hit, name);
    let Some(t) = e.find_target() else {
        if e.log_issues() {
            e.log_warning("Got attacked but couldn't find a target".into());
        }
        return r;
    };
    for ally in e.initial_allies() {
        e.ally_call(ally, "Intimidate", t, None);
    }
    r
}

/// port: Rust.Ai.Gen2.State_Bark.OnStateEnter
pub fn bark_enter(p: &mut PlayAnimation, e: &mut (impl PredatorEnv + AnimEnv)) -> Status {
    let Some(t) = e.find_target() else { return Status::FAILURE };
    e.blackboard_add("WolfNearbyAlreadyBarked");
    for ally in e.initial_allies() {
        e.ally_blackboard_add(ally, "WolfNearbyAlreadyBarked");
        let len = e.clip_length(p.get_animation());
        let delay = (len + e.range("Rust.Ai.Gen2.State_Bark.OnStateEnter", -0.5, 0.5)).max(0.0);
        e.ally_call(ally, "Bark", t, Some(delay));
    }
    p.enter(e)
}

/// port: Rust.Ai.Gen2.State_Howl.OnStateEnter
pub fn howl_enter(p: &mut PlayAnimation, e: &mut (impl PredatorEnv + AnimEnv)) -> Status {
    let Some(t) = e.find_target() else { return Status::FAILURE };
    let at = e.position(t);
    if !e.can_reach(at, true) {
        e.agent_reset_path();
        return Status::FAILURE;
    }
    e.blackboard_add("WolfNearbyAlreadyHowled");
    for ally in e.initial_allies() {
        e.ally_blackboard_add(ally, "WolfNearbyAlreadyHowled");
        e.ally_call(ally, "Howl", t, Some(1.0));
    }
    p.enter(e)
}

/// `State_CrocTurn`'s clips.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CrocTurn {
    pub play: PlayAnimation,
    pub turn90_l: Option<String>,
    pub turn90_r: Option<String>,
    pub turn180: Option<String>,
}

impl CrocTurn {
    /// port: Rust.Ai.Gen2.State_CrocTurn.OnStateEnter
    pub fn enter(&mut self, e: &mut (impl PredatorEnv + AnimEnv)) -> Status {
        let Some(p) = e.find_target_position() else { return Status::FAILURE };
        let to = math::normalized(math::sub(p, e.owner_position()));
        let fwd = e.owner_forward();
        let ang = math::angle(fwd, to);
        let n = if fwd[2] * to[0] - fwd[0] * to[2] >= 0.0 { ang } else { -ang };
        self.play.animation = if n.abs() > 130.0 {
            self.turn180.clone()
        } else if n > 0.0 {
            self.turn90_r.clone()
        } else {
            self.turn90_l.clone()
        };
        self.play.enter(e)
    }
}

/// `State_CrocIntimidate`'s `remainingDuration`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CrocIntimidate {
    pub remaining_duration: f32,
}

impl CrocIntimidate {
    /// port: Rust.Ai.Gen2.State_CrocIntimidate.OnStateEnter
    /// `health_fraction` None: not a `BaseCombatEntity`.
    pub fn enter(&mut self, health_fraction: Option<f32>) -> Status {
        let Some(h) = health_fraction else { return Status::FAILURE };
        self.remaining_duration = math::remap_clamped(h, 1.0, 0.3, 5.0, 0.0);
        if self.remaining_duration == 0.0 { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.State_CrocIntimidate.OnStateUpdate
    pub fn update(&mut self, dt: f32) -> Status {
        if self.remaining_duration > 0.0 {
            self.remaining_duration -= dt;
            if self.remaining_duration <= 0.0 {
                return Status::SUCCESS;
            }
        }
        Status::NONE
    }
}
