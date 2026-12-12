//! `RootMotionPlayer` and its pooled `PlayServerState`, faithful and unwired (the wired montage
//! clock is [`crate::montage`]). The player owns its states in a pool; a state's handle is what
//! `State_*` fields hold (`animState`). Engine reads and writes go through [`RootMotionEnv`].

use crate::agent::rotation;
use crate::math::{self, V3};
use crate::montage::Clip;
use rsf_unity::arr::{Q4, arr4, mul, quat4, rotate};
use rsf_unity::unity;

/// A `PlayServerState` in the player's pool.
pub type PlayHandle = u32;

/// An `AnimationCurve` of a `RootMotionData`, evaluated by the host.
pub type CurveId = u32;

/// A `RootMotionData`'s curves, which `PlayServerState.Step` reads.
pub trait CurveEnv {
    /// `AnimationCurve.Evaluate(t)`.
    fn curve_eval(&mut self, c: CurveId, t: f32) -> f32;
    /// `AnimationCurve.length` (key count).
    fn curve_len(&mut self, c: CurveId) -> i32;
}

/// The engine side of the player: transform, agent, network, invokes and curves.
pub trait RootMotionEnv: CurveEnv {
    fn position(&mut self) -> V3;
    fn set_position(&mut self, p: V3);
    fn rotation(&mut self) -> Q4;
    fn set_rotation(&mut self, q: Q4);
    /// `UnityEngine.Time.deltaTime`.
    fn delta_time(&mut self) -> f32;
    /// `BaseNPC2.MovesOnNavmesh`; None = the owner is no `BaseNPC2`.
    fn npc2_moves_on_navmesh(&mut self) -> Option<bool>;
    /// `Agent.Pause(this)` / `Agent.Unpause(this)`.
    fn agent_pause(&mut self);
    fn agent_unpause(&mut self);
    /// `Agent.Move(deltaNS)`.
    fn agent_move(&mut self, delta_nav: V3);
    fn world_to_nav(&mut self, p: V3) -> V3;
    /// `ClientRPC(NetworkGroup("CL_PlayMontageDelayed"), hash)`.
    fn rpc_play_montage_delayed(&mut self, hash: i32);
    /// `ClientRPC(NetworkGroup("CL_PlayAdditiveMontage"), hash)`.
    fn rpc_play_additive(&mut self, hash: i32);
    /// `ClientRPC(NetworkGroup("CL_StopMontage"))`.
    fn rpc_stop_montage(&mut self);
    /// `Animator.StringToHash(name)`.
    fn string_to_hash(&self, name: &str) -> i32;
    /// `baseEntity.InvokeRepeating(PlayServerTickAction, 0, 0)` / `CancelInvoke(PlayServerTickAction)`.
    fn invoke_repeating_tick(&mut self);
    fn cancel_tick(&mut self);
    fn log_issues(&self) -> bool;
    fn log_error(&mut self, msg: String);
}

/// `RootMotionData`: the in-place clip and the root's motion curves (None = a null curve).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RootMotionData {
    pub name: String,
    pub in_place: Option<Clip>,
    pub x_motion: Option<CurveId>,
    pub y_motion: Option<CurveId>,
    pub z_motion: Option<CurveId>,
    pub y_rotation: Option<CurveId>,
}

/// `RootMotionPlayer.Warp`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Warp {
    pub start: f32,
    pub end: f32,
    pub translation: V3,
    pub rotation: f32,
}

/// `RootMotionPlayer.PlayServerState`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayServerState {
    pub clip: Option<Clip>,
    pub rm: Option<RootMotionData>,
    pub elapsed: f32,
    pub initial_location: V3,
    pub initial_rotation: Q4,
    pub warps: Option<Vec<Warp>>,
    pub constrain_to_navmesh: bool,
    pub last_unscaled_offset: V3,
    pub last_unscaled_rotation: f32,
    pub is_playing: bool,
    pub pause_agent: bool,
    pub playback_speed: f32,
}

const IDENTITY: Q4 = [0.0, 0.0, 0.0, 1.0];

impl Default for PlayServerState {
    /// The field initializers (`constrainToNavmesh` is false until the first `Reset`).
    fn default() -> Self {
        Self {
            clip: None,
            rm: None,
            elapsed: 0.0,
            initial_location: [0.0; 3],
            initial_rotation: [0.0; 4],
            warps: None,
            constrain_to_navmesh: false,
            last_unscaled_offset: [0.0; 3],
            last_unscaled_rotation: 0.0,
            is_playing: false,
            pause_agent: true,
            playback_speed: 1.0,
        }
    }
}

fn eval(env: &mut impl CurveEnv, c: Option<CurveId>, t: f32) -> f32 {
    // a null curve throws in vanilla; ours reads 0
    c.map_or(0.0, |c| env.curve_eval(c, t))
}

impl PlayServerState {
    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.Reset
    pub fn reset(&mut self) {
        self.is_playing = false;
        self.pause_agent = true;
        self.playback_speed = 1.0;
        self.rm = None;
        self.clip = None;
        self.initial_rotation = IDENTITY;
        self.warps = None;
        self.constrain_to_navmesh = true;
        self.elapsed = 0.0;
        self.last_unscaled_offset = [0.0; 3];
        self.last_unscaled_rotation = 0.0;
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.Facepunch.Pool.IPooled.EnterPool
    pub fn enter_pool(&mut self) {
        self.reset();
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.Facepunch.Pool.IPooled.LeavePool
    pub fn leave_pool(&mut self) {
        self.reset();
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.SeedMotionAccumulators
    pub fn seed_motion_accumulators(&mut self, env: &mut impl CurveEnv) {
        let Some(rm) = &self.rm else { return };
        let curves = [rm.x_motion, rm.y_motion, rm.z_motion, rm.y_rotation];
        let s = curves.map(|c| match c {
            Some(c) if env.curve_len(c) != 0 => env.curve_eval(c, 0.0),
            _ => 0.0,
        });
        self.last_unscaled_offset = [s[0], s[1], s[2]];
        self.last_unscaled_rotation = s[3];
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.GetAnimHash
    /// None = vanilla's null clip (it logs, then throws).
    pub fn anim_hash(&self, env: &mut impl RootMotionEnv) -> Option<i32> {
        if let Some(rm) = &self.rm {
            if rm.in_place.is_none() {
                env.log_error(format!("RootMotionPlayer.PlayServer: rmData.inPlaceAnimation is null for {}", rm.name));
            }
            return rm.in_place.as_ref().map(|c| env.string_to_hash(&c.name));
        }
        if self.clip.is_none() {
            env.log_error("RootMotionPlayer.PlayServer: animClip is null".into());
        }
        self.clip.as_ref().map(|c| env.string_to_hash(&c.name))
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.GetAnimLength
    /// (a null clip throws in vanilla; ours reads 0.)
    pub fn anim_length(&self) -> f32 {
        match &self.rm {
            Some(rm) => rm.in_place.as_ref().map_or(0.0, |c| c.length),
            None => self.clip.as_ref().map_or(0.0, |c| c.length),
        }
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.Step
    /// False = the clip ended.
    pub fn step(&mut self, env: &mut impl CurveEnv, dt: f32, location: &mut V3, rotation: &mut Q4, z_offset: f32) -> bool {
        let w = f64::from;
        if self.elapsed >= self.anim_length() {
            return false;
        }
        let dt = dt * self.playback_speed;
        let Some(rm) = self.rm.clone() else {
            self.elapsed += dt;
            return w(self.elapsed) < w(self.anim_length()) - 0.25 * w(self.playback_speed);
        };
        let t = self.elapsed;
        let off = [
            eval(env, rm.x_motion, t),
            if self.constrain_to_navmesh { 0.0 } else { eval(env, rm.y_motion, t) },
            eval(env, rm.z_motion, t),
        ];
        let rot = eval(env, rm.y_rotation, t);
        let mut v = math::sub(off, self.last_unscaled_offset);
        let mut r = rot - self.last_unscaled_rotation;
        self.last_unscaled_offset = off;
        self.last_unscaled_rotation = rot;
        for wp in self.warps.iter().flatten() {
            if wp.start <= t && t <= wp.end {
                v = [v[0] * wp.translation[0], v[1] * wp.translation[1], v[2] * wp.translation[2]];
                r *= wp.rotation;
            }
        }
        let moved = rotate(self.initial_rotation, v);
        let bone = [0.0, 0.0, -z_offset];
        *location = math::sub(*location, rotate(*rotation, bone));
        *location = math::add(*location, moved);
        *rotation = mul(*rotation, arr4(unity::euler(rsf_physics::v3(0.0, r, 0.0))));
        *location = math::add(*location, rotate(*rotation, bone));
        self.elapsed += dt;
        w(self.elapsed) < w(self.anim_length()) - 0.25 * w(self.playback_speed)
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.Track
    pub fn track(&mut self, owner: V3, target: V3, rotation: Q4, speed: f32, dt: f32) -> Q4 {
        let forward = math::normalize_xz(math::sub(target, owner));
        self.initial_rotation = rotation::rotate_towards_mono(self.initial_rotation, rotation::look_rotation_native(forward), speed * dt);
        let inv = arr4(unity::inverse(quat4(rotation)));
        mul(rotation, mul(inv, self.initial_rotation))
    }
}

/// port: Rust.Ai.Gen2.RootMotionPlayer.get_PlayServerTickAction — the `PlayServerTick` delegate, by name.
pub const PLAY_SERVER_TICK: &str = "PlayServerTick";

/// `RootMotionPlayer`: its serialized offset, its pool and `currentPlayState`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RootMotionPlayer {
    pub root_bone_local_z_offset: f32,
    pub pool: Vec<PlayServerState>,
    free: Vec<PlayHandle>,
    pub current: Option<PlayHandle>,
}

/// port: Rust.Ai.Gen2.RootMotionPlayer.get_MovesOnNavmesh
pub fn moves_on_navmesh(env: &mut impl RootMotionEnv) -> bool {
    env.npc2_moves_on_navmesh().unwrap_or(true)
}

impl RootMotionPlayer {
    pub fn state(&self, h: PlayHandle) -> Option<&PlayServerState> {
        self.pool.get(h as usize)
    }

    pub fn state_mut(&mut self, h: PlayHandle) -> Option<&mut PlayServerState> {
        self.pool.get_mut(h as usize)
    }

    /// `Facepunch.Pool.Get<PlayServerState>()` (`LeavePool` on the way out).
    fn take(&mut self) -> PlayHandle {
        let h = self.free.pop().unwrap_or_else(|| {
            self.pool.push(PlayServerState::default());
            (self.pool.len() - 1) as PlayHandle
        });
        if let Some(s) = self.state_mut(h) {
            s.leave_pool();
        }
        h
    }

    /// `Facepunch.Pool.Free(ref state)` (`EnterPool` on the way in).
    fn free(&mut self, h: PlayHandle) {
        if let Some(s) = self.state_mut(h) {
            s.enter_pool();
            self.free.push(h);
        }
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.TakeFromPool(RootMotionData,UnityEngine.Transform)
    pub fn take_root_motion(&mut self, env: &mut impl RootMotionEnv, data: RootMotionData) -> PlayHandle {
        let h = self.take();
        let (p, q) = (env.position(), env.rotation());
        if let Some(s) = self.state_mut(h) {
            s.rm = Some(data);
            s.initial_location = p;
            s.initial_rotation = q;
            s.seed_motion_accumulators(env);
        }
        h
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer+PlayServerState.TakeFromPool(UnityEngine.AnimationClip,UnityEngine.Transform,System.Single,System.Boolean)
    pub fn take_clip(&mut self, env: &mut impl RootMotionEnv, clip: Clip, speed: f32, pause_agent: bool) -> PlayHandle {
        let h = self.take();
        let (p, q) = (env.position(), env.rotation());
        if let Some(s) = self.state_mut(h) {
            s.clip = Some(clip);
            s.initial_location = p;
            s.initial_rotation = q;
            s.playback_speed = if speed > 0.0 { speed } else { 1.0 };
            s.pause_agent = pause_agent;
        }
        h
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServerAndTakeFromPool(RootMotionData)
    pub fn play_root_motion(&mut self, env: &mut impl RootMotionEnv, data: RootMotionData) -> PlayHandle {
        let h = self.take_root_motion(env, data);
        self.play_server(env, h);
        h
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServerAndTakeFromPool(UnityEngine.AnimationClip,System.Single,System.Boolean)
    /// Defaults: speed 1, pauseAgent true.
    pub fn play_clip(&mut self, env: &mut impl RootMotionEnv, clip: Clip, speed: f32, pause_agent: bool) -> PlayHandle {
        let h = self.take_clip(env, clip, speed, pause_agent);
        self.play_server(env, h);
        h
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServer
    pub fn play_server(&mut self, env: &mut impl RootMotionEnv, h: PlayHandle) {
        let Some(s) = self.state(h) else { return };
        if s.rm.is_none() && s.clip.is_none() {
            if env.log_issues() {
                env.log_error("RootMotionPlayer.PlayServer: state.rmData and state.animClip are both null".into());
            }
            return;
        }
        if let Some(c) = self.current {
            self.stop_server(env, c, true);
        }
        self.current = Some(h);
        let Some(s) = self.state_mut(h) else { return };
        s.is_playing = true;
        let pause = s.pause_agent;
        // a null clip's GetAnimHash throws: vanilla stops here, playing but never ticked
        let Some(hash) = self.state(h).and_then(|s| s.anim_hash(env)) else { return };
        env.rpc_play_montage_delayed(hash);
        if pause && moves_on_navmesh(env) {
            env.agent_pause();
        }
        env.invoke_repeating_tick();
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServerAdditive
    pub fn play_server_additive(&self, env: &mut impl RootMotionEnv, clip: &Clip) {
        let hash = env.string_to_hash(&clip.name);
        env.rpc_play_additive(hash);
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.PlayServerTick
    pub fn play_server_tick(&mut self, env: &mut impl RootMotionEnv) {
        let mut loc = env.position();
        let mut rot = env.rotation();
        let Some(h) = self.current else { return };
        let dt = env.delta_time();
        let off = self.root_bone_local_z_offset;
        let Some(s) = self.state_mut(h) else { return };
        let ended = !s.step(env, dt, &mut loc, &mut rot, off);
        if s.rm.is_some() {
            if s.constrain_to_navmesh {
                let to = env.world_to_nav(loc);
                let here = env.position();
                let from = env.world_to_nav(here);
                env.agent_move(math::sub(to, from));
            } else {
                env.set_position(loc);
            }
            env.set_rotation(rot);
        }
        if ended {
            self.stop_server(env, h, false);
            self.current = None;
        }
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.Track
    /// Defaults: speed 45, `time_step` None = `Time.deltaTime`.
    pub fn track(&mut self, env: &mut impl RootMotionEnv, target: V3, speed: f32, time_step: Option<f32>) {
        let Some(h) = self.current else { return };
        if self.state(h).is_none_or(|s| s.rm.is_none()) {
            return;
        }
        let dt = time_step.unwrap_or_else(|| env.delta_time());
        let (owner, rot) = (env.position(), env.rotation());
        if let Some(s) = self.state_mut(h) {
            let q = s.track(owner, target, rot, speed, dt);
            env.set_rotation(q);
        }
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.StopServer
    /// Default interrupt true.
    pub fn stop_server(&mut self, env: &mut impl RootMotionEnv, h: PlayHandle, interrupt: bool) {
        let Some(s) = self.state_mut(h).filter(|s| s.is_playing) else { return };
        s.is_playing = false;
        if self.current == Some(h) {
            env.cancel_tick();
            env.agent_unpause();
            self.current = None;
        }
        if interrupt {
            env.rpc_stop_montage();
        }
    }

    /// port: Rust.Ai.Gen2.RootMotionPlayer.StopServerAndReturnToPool
    /// Default interrupt true; clears `h`.
    pub fn stop_and_return(&mut self, env: &mut impl RootMotionEnv, h: &mut Option<PlayHandle>, interrupt: bool) {
        if let Some(x) = h.take() {
            self.stop_server(env, x, interrupt);
            self.free(x);
        }
    }
}
