//! `State_AttackUnreachable` (Wolf2): a leap at a target the navmesh can't reach, a bite at the
//! top, and a leap back, driven by its root-motion clip's curves with the agent paused.

use super::attack::BITE;
use super::hunt_env::HuntEnv;
use super::reachable::can_jump_from_pos_to_pos;
use super::{AnimEnv, AnimHandle, StateEnv};
use crate::agent::rotation::look_rotation_native;
use crate::fsm::Status;
use crate::fsm::states::attack::CombatEnv;
use crate::math::{self, V3};
use crate::sense::lock::LockHandle;
use rsf_unity::arr::{Q4, arr4, mul, quat4};

/// What the state reads past the shared leaves.
pub trait UnreachableEnv: HuntEnv + CombatEnv + AnimEnv {
    /// `target is BasePlayer`.
    fn is_player(&mut self, id: u64) -> bool;
    /// `basePlayer.IsOnGround()`.
    fn player_on_ground(&mut self, id: u64) -> bool;
    /// port: Rust.Ai.Gen2.State_AttackUnreachable.SampleGroundPositionUnderTarget
    /// `Agent.SampleGroundPositionWithPhysics(target pos, out hit, 2, BasePlayer.GetRadius())`, the
    /// hit's point in world space.
    fn sample_ground_under(&mut self, player: u64) -> (bool, V3);
    fn owner_rotation(&self) -> Q4;
    /// `Owner.transform.position = p`.
    fn set_owner_position(&mut self, p: V3);
    /// `Agent.Pause(this)` / `Agent.Unpause(this)`.
    fn agent_pause_by_state(&mut self, on: bool);
    /// `Agent.IsJumping = on`.
    fn set_agent_jumping(&mut self, on: bool);
    /// `animClip.<curve>.Evaluate(t)`, `animClip` by its asset name.
    fn curve(&mut self, anim_clip: Option<&str>, curve: Curve, t: f32) -> f32;
}

pub use crate::motion_curves::Curve;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    PreJump,
    Jump,
    Attack,
    JumpBack,
    PostJumpBack,
}

const DAMAGE: f32 = 35.0;
const MELEE_ATTACK_RANGE: f32 = 1.7;
const PUSH_RANGE: f32 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub struct AttackUnreachable {
    pub pre_jump_end: f32,
    pub jump_end: f32,
    pub attack_end: f32,
    pub jump_back_end: f32,
    pub post_jump_back_end: f32,
    /// `animClip.inPlaceAnimation`'s name.
    pub clip: Option<String>,
    /// `animClip`'s (the `RootMotionData`'s) name.
    pub anim_clip: Option<String>,
    pub start_location: V3,
    pub start_rotation: Q4,
    pub destination: V3,
    pub elapsed: f32,
    pub lock: Option<LockHandle>,
    pub phase: Phase,
    pub previous_offset_z: f32,
    pub anim: Option<AnimHandle>,
}

impl Default for AttackUnreachable {
    fn default() -> Self {
        Self {
            pre_jump_end: 0.29,
            jump_end: 0.395,
            attack_end: 0.67,
            jump_back_end: 0.765,
            post_jump_back_end: 0.95,
            clip: None,
            anim_clip: None,
            start_location: [0.0; 3],
            start_rotation: [0.0, 0.0, 0.0, 1.0],
            destination: [0.0; 3],
            elapsed: 0.0,
            lock: None,
            phase: Phase::PreJump,
            previous_offset_z: 0.0,
            anim: None,
        }
    }
}

fn with_y0(v: V3) -> V3 {
    [v[0], 0.0, v[2]]
}

fn forward(q: Q4) -> V3 {
    math::rotate(q, [0.0, 0.0, 1.0])
}

/// `(a + b) * 0.5f` with `y = Max(a.y, b.y)`.
fn apex(a: V3, b: V3) -> V3 {
    let mut m = math::scale(math::add(a, b), 0.5);
    m[1] = a[1].max(b[1]);
    m
}

/// port: Rust.Ai.Gen2.State_AttackUnreachable.ThreePointLerp
fn three_point_lerp(a: V3, b: V3, c: V3, t: f32) -> V3 {
    rsf_unity::arr::lerp(rsf_unity::arr::lerp(a, b, t), rsf_unity::arr::lerp(b, c, t), t)
}

impl AttackUnreachable {
    fn z(&self, e: &mut impl UnreachableEnv) -> f32 {
        e.curve(self.anim_clip.as_deref(), Curve::ZMotion, self.elapsed)
    }

    /// port: Rust.Ai.Gen2.State_AttackUnreachable.OnStateEnter
    pub fn enter(&mut self, e: &mut impl UnreachableEnv) -> Status {
        let Some(t) = StateEnv::find_target(e).filter(|&t| e.is_player(t)) else { return Status::FAILURE };
        self.destination = StateEnv::position(e, t);
        if !e.player_on_ground(t) {
            let (ok, d) = e.sample_ground_under(t);
            self.destination = d;
            if !ok {
                return Status::FAILURE;
            }
        }
        if !can_jump_from_pos_to_pos(e, e.owner_position(), self.destination) {
            return Status::FAILURE;
        }
        e.agent_pause_by_state(true);
        self.elapsed = 0.0;
        self.lock = e.lock_target();
        self.anim = e.play(self.clip.as_deref());
        self.set_phase(e, Phase::PreJump);
        Status::NONE
    }

    /// port: Rust.Ai.Gen2.State_AttackUnreachable.SetPhase
    fn set_phase(&mut self, e: &mut impl UnreachableEnv, phase: Phase) {
        self.phase = phase;
        self.previous_offset_z = self.z(e);
        match phase {
            Phase::Jump => {
                if let Some(t) = StateEnv::find_target(e).filter(|&t| e.is_player(t)) {
                    self.destination = e.sample_ground_under(t).1;
                }
                self.start_location = e.owner_position();
                e.set_owner_rotation(look_rotation_native(with_y0(math::sub(self.destination, e.owner_position()))));
                e.set_agent_jumping(true);
            }
            Phase::Attack => {
                self.start_rotation = e.owner_rotation();
                if let Some(t) = StateEnv::find_target(e) {
                    // inline in vanilla's tick; the host lands both after it (TODO(exact) there)
                    if e.is_combat_entity(t) && math::distance(e.owner_position(), StateEnv::position(e, t)) <= MELEE_ATTACK_RANGE {
                        e.on_attacked(t, DAMAGE, BITE);
                    }
                    if e.is_player(t) && math::distance(e.owner_position(), StateEnv::position(e, t)) <= PUSH_RANGE {
                        let f = math::add(math::scale(forward(e.owner_rotation()), 10.0), [0.0, 3.0, 0.0]);
                        e.do_push(t, f);
                    }
                }
            }
            Phase::PostJumpBack => e.set_agent_jumping(false),
            Phase::PreJump | Phase::JumpBack => {}
        }
    }

    /// port: Rust.Ai.Gen2.State_AttackUnreachable.OnStateUpdate
    pub fn update(&mut self, e: &mut impl UnreachableEnv, dt: f32, length: f32) -> Status {
        self.elapsed += dt;
        let n = self.elapsed / length.max(0.001);
        if self.phase == Phase::PreJump {
            let b = look_rotation_native(with_y0(math::sub(self.destination, e.owner_position())));
            e.set_owner_rotation(arr4(rsf_unity::unity::slerp(quat4(e.owner_rotation()), quat4(b), 2.0 * dt)));
            let z = self.z(e);
            let v = math::scale(forward(e.owner_rotation()), z - self.previous_offset_z);
            self.previous_offset_z = z;
            e.set_owner_position(math::add(e.owner_position(), v));
            if n >= self.pre_jump_end {
                self.set_phase(e, Phase::Jump);
            }
        }
        if self.phase == Phase::Jump {
            let mid = apex(self.start_location, self.destination);
            let t = math::remap_clamped(n, self.pre_jump_end, self.jump_end, 0.0, 1.0);
            e.set_owner_position(three_point_lerp(self.start_location, mid, self.destination, t));
            if n >= self.jump_end {
                self.set_phase(e, Phase::Attack);
            }
        }
        if self.phase == Phase::Attack {
            let deg = e.curve(self.anim_clip.as_deref(), Curve::YRotation, self.elapsed);
            let turn = arr4(rsf_unity::unity::angle_axis(deg, rsf_physics::Vec3::UP));
            e.set_owner_rotation(mul(self.start_rotation, turn));
            if n > self.attack_end {
                self.set_phase(e, Phase::JumpBack);
            }
        }
        if self.phase == Phase::JumpBack {
            let mid = apex(self.start_location, self.destination);
            let t = math::remap_clamped(n, self.attack_end, self.jump_back_end, 0.0, 1.0);
            e.set_owner_position(three_point_lerp(self.destination, mid, self.start_location, t));
            e.set_owner_rotation(look_rotation_native(with_y0(math::sub(self.start_location, self.destination))));
            if n >= self.jump_back_end {
                self.set_phase(e, Phase::PostJumpBack);
            }
        }
        if self.phase == Phase::PostJumpBack {
            let z = self.z(e);
            let v = math::scale(forward(e.owner_rotation()), z - self.previous_offset_z);
            self.previous_offset_z = z;
            e.set_owner_position(math::sub(e.owner_position(), v));
        }
        if n >= self.post_jump_back_end { Status::SUCCESS } else { Status::NONE }
    }

    /// port: Rust.Ai.Gen2.State_AttackUnreachable.OnStateExit
    pub fn exit(&mut self, e: &mut impl UnreachableEnv) {
        e.stop(&mut self.anim, true);
        e.unlock_target(&mut self.lock);
        e.agent_pause_by_state(false);
        if self.phase != Phase::PostJumpBack {
            e.set_agent_jumping(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_unreachable_leap_arc() {
        let (a, c) = ([0.0, 1.0, 0.0], [4.0, 3.0, 2.0]);
        let b = apex(a, c);
        assert_eq!(b, [2.0, 3.0, 1.0]);
        assert_eq!(three_point_lerp(a, b, c, 0.0), a);
        assert_eq!(three_point_lerp(a, b, c, 1.0), c);
        // Vector3.Lerp clamps t
        assert_eq!(three_point_lerp(a, b, c, 2.0), c);
        assert_eq!(three_point_lerp(a, b, c, 0.5), [2.0, 2.5, 1.0]);
    }
}
