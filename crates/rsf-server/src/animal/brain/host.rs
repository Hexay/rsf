//! A brain's host (the tick: tick.rs). It owns, for a tick, the brain's parts, the shared navmesh,
//! layers and Random (taken out of the world, so the stored `Fsm<Host>` needs no borrow), answers
//! the guards (`fsm::Host`) and the bodies' leaves (env.rs), and queues the RPCs it sends.

use bevy_ecs::prelude::*;
use rsf_ai::animal::{Kind, Leaf};
use rsf_ai::fsm::{self, Status, guards};
use rsf_ai::math;
use rsf_ai::senses::Facts;
use rsf_nav::NavMesh;

use super::{Ai, Excl, Parts};
use crate::combat::hurt::Combat;
use crate::entity::{Networkable, Transform};
use crate::rand::lend::{Lent, lend_detached};
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::world::layers::TerrainLayers;

pub struct Host {
    pub(super) parts: Parts,
    pub(super) nav: Option<NavMesh>,
    pub(super) layers: Option<TerrainLayers>,
    /// The world's draw resources for the tick (vanilla's `Random` sites).
    pub(super) rand: Lent,
    /// Every draw from this generator instead (vanilla's global stream: `restore::enter`, entry_pins.rs).
    pub(super) forced: Option<super::entry_pins::Forced>,
    /// `SetState` nesting depth.
    pub(super) set_depth: u32,
    pub(super) now: f64,
    pub(super) dt: f32,
    pub(super) smooth_dt: f32,
    pub(super) health: f32,
    /// The owner's pose when it has no agent.
    pub(super) pose: ([f32; 3], [f32; 4]),
    /// `Owner.transform.position` as the tick starts: the agent's last write, not its position since.
    pub(super) transform_position: [f32; 3],
    /// The senses' target as the tick found it (its facts).
    pub(super) target: Option<Facts>,
    /// A bite with no delay (`ScheduleDamage` → `DoDamage` at once).
    pub(super) bite_now: bool,
    /// `StartRagdoll` with no delay.
    pub(super) ragdoll_now: bool,
    /// RPCs to the owner's group: (name, args).
    pub(super) sends: Vec<(&'static str, Vec<u8>)>,
    /// Networked flag changes (`SetFlag` with `SendNetworkUpdate`), in order.
    pub(super) flags: Vec<(i32, bool)>,
    /// A critter's `HasCloseConnections` when its check is due this tick (`critter::close_connections`).
    pub(super) close_connections: Option<bool>,
    /// `lastAttackedTime` (0 when never: vanilla's guard reads `> 0`).
    pub(super) last_attacked: f32,
    /// A predator state's own `Agent.Pause(this)` (`State_AttackUnreachable`; kept on its graph).
    pub(super) state_pause: bool,
    /// `target`'s `GetMounted() != null` (the water cache's 0.5 m sample, guard_env.rs).
    pub(super) target_mounted: bool,
    /// `InvokeRepeating(PlayServerTickAction, 0, 0)` (true) / `CancelInvoke` (false), in call order.
    pub(super) montage_invokes: Vec<bool>,
    /// `State_Roam.Reset`'s `SetHealth(MaxHealth())`, landed after the tick (tick.rs `land`).
    pub(super) heal: bool,
    /// `crate::npc::ai_move` as the tick starts (Trans_IsNavmeshReady).
    pub(super) ai_move: bool,
    pub(super) height: crate::world::height::HeightMap,
    /// `Reserved1`, with this tick's changes (agent_side.rs).
    pub(super) swimming: bool,
}

/// [`Host::target_mounted`] for `target`.
pub(super) fn mounted_of(world: &World, target: Option<&Facts>) -> bool {
    target
        .and_then(|f| world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(f.id)).copied())
        .is_some_and(|t| crate::entity::player_flags::is_mounted(world, t))
}

/// One `RootMotionData`'s curves (rsf-ai `MotionCurves::data` ids), evaluated as
/// predator_kinds.rs's `curve` does. TODO(exact): a null or skipped curve reads as an empty one
/// (vanilla's `Step` throws on a null; brain init warns of a skipped one). Wolf2's have neither.
pub(super) struct RmCurves<'a> {
    curves: &'a rsf_ai::motion_curves::MotionCurves,
    rm: &'a str,
}

impl<'a> RmCurves<'a> {
    pub(super) fn of(curves: &'a rsf_ai::motion_curves::MotionCurves, rm: &'a str) -> Self {
        Self { curves, rm }
    }

    fn keys(&self, c: rsf_ai::root_motion::CurveId) -> &'a [[f32; 4]] {
        rsf_ai::motion_curves::Curve::of(c).and_then(|curve| self.curves.keys(self.rm, curve)).unwrap_or(&[])
    }
}

impl rsf_ai::root_motion::CurveEnv for RmCurves<'_> {
    fn curve_eval(&mut self, c: rsf_ai::root_motion::CurveId, t: f32) -> f32 {
        crate::math::curve::evaluate(self.keys(c), t)
    }

    fn curve_len(&mut self, c: rsf_ai::root_motion::CurveId) -> i32 {
        self.keys(c).len() as i32
    }
}

/// The rand site of a namespaced `Rust.Ai.Gen2.Type.Method` (rand sites are `Type.Method`).
pub(super) fn site_name(s: &str) -> &str {
    s.strip_prefix("Rust.Ai.Gen2.").unwrap_or(s)
}

/// `BaseCombatEntity.lastAttackedTime` on vanilla's clock (0 = never attacked).
pub(super) fn last_attacked_of(world: &World, e: Entity) -> f32 {
    world.get::<crate::combat::hurt::LastAttacked>(e).map_or(0.0, |a| crate::clocks::vanilla::at(world, f64::from(a.0)) as f32)
}

/// The brain's `ServerPosition` and rotation: its agent's, else the transform's.
pub(super) fn pose_of(parts: &Parts, tf: &Transform) -> (math::V3, [f32; 4]) {
    let r = tf.rotation;
    let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    parts.agent.as_ref().map_or(([tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]), |a| (a.position, a.rotation))
}

fn health_fraction(world: &World, e: Entity) -> f32 {
    let health = world.get::<Combat>(e).map_or(0.0, |c| c.health);
    let max = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.start_health);
    max.filter(|&m| m > 0.0).map_or(1.0, |m| health / m)
}

impl Host {
    /// Brain `e`'s host over `parts` at `pose`, lent `ai`'s navmesh, `layers` and the world's draws
    /// (tick.rs `give_back` returns them).
    pub(super) fn lend(world: &mut World, e: Entity, ai: &mut Ai, layers: &mut Option<TerrainLayers>, parts: Parts, pose: (math::V3, [f32; 4]), target: Option<Facts>) -> Host {
        let time = *world.resource::<SimTime>();
        let target_mounted = mounted_of(world, target.as_ref());
        Host {
            parts,
            nav: ai.nav.take().map(Excl::into_inner),
            layers: layers.take(),
            rand: lend_detached(world),
            forced: None,
            set_depth: 0,
            now: crate::clocks::vanilla::time(world),
            dt: crate::determinism::start::delta(world),
            smooth_dt: time.smooth_delta(),
            health: health_fraction(world, e),
            pose,
            transform_position: world.get::<Transform>(e).map_or(pose.0, |tf| [tf.position.x, tf.position.y, tf.position.z]),
            target,
            bite_now: false,
            ragdoll_now: false,
            sends: Vec::new(),
            flags: Vec::new(),
            close_connections: None,
            last_attacked: last_attacked_of(world, e),
            state_pause: false,
            target_mounted,
            montage_invokes: Vec::new(),
            heal: false,
            ai_move: crate::npc::ai_move(world),
            height: world.resource::<crate::world::WorldInfo>().height.clone(),
            swimming: crate::base::flags::has(world, e, crate::base::flags::RESERVED1),
        }
    }

    pub(super) fn unpause(&mut self, clip: usize) {
        if self.parts.clips[clip].pauses {
            self.release_pause();
        }
    }

    /// port: Rust.Ai.Gen2.SenseComponent.FindTarget
    /// An untargetable target is cleared and forgotten.
    #[crate::probe::hit]
    pub(super) fn find_target(&mut self) -> Option<Facts> {
        if find_target(&mut self.parts, self.target.as_ref(), self.now) {
            return self.target.clone();
        }
        self.target = None;
        None
    }
}

/// `Senses.FindTarget` with `target` = the target's facts: false clears an untargetable one (and
/// its memory).
pub(super) fn find_target(parts: &mut Parts, target: Option<&Facts>, now: f64) -> bool {
    let s = &mut parts.senses;
    if s.can_target(target, now) {
        return true;
    }
    if let Some(t) = s.target {
        parts.sight.memory.remove(t);
    }
    s.clear_target();
    false
}

impl Host {
    /// port: Rust.Ai.Gen2.Trans_TargetInRange.EvaluateInternal
    /// (`TimeToPredict` and `MaxHeightDifference` are 0 in BasicAnimalFsm.)
    #[crate::probe::hit]
    fn target_in_range(&mut self, range: f32, offset: [f32; 3]) -> bool {
        let Some(t) = self.find_target() else { return false };
        // Owner.transform: the position as the tick starts; ours keeps Track's mid-tick rotation writes on the agent
        // TODO(exact): TransformDirection(Offset) by Owner.transform.rotation, not the agent's rotation
        let pos = self.transform_position;
        let rot = self.parts.agent.as_ref().map_or(self.pose.1, |a| a.rotation);
        let from = if offset != [0.0; 3] { math::add(pos, math::rotate(rot, offset)) } else { pos };
        math::distance(t.position, from) <= range
    }

    pub(super) fn guard(&mut self, leaf: &mut Leaf) -> bool {
        if let Some(r) = self.critter_guard(leaf) {
            return r;
        }
        match *leaf {
            Leaf::IsNavmeshReady => self.navmesh_ready(),
            Leaf::IsHealthBelow { fraction } => guards::is_health_below_percentage(self, fraction),
            Leaf::IsInWater { min_depth } => guards::is_in_water(self, min_depth),
            Leaf::HasTarget => guards::has_target(self),
            Leaf::IsAfraidOfTarget => guards::is_afraid_of_target(self),
            Leaf::TargetIsInSafeZone => guards::target_is_in_safe_zone(self),
            Leaf::IsTargetInWater => guards::is_target_in_water(self),
            Leaf::TargetInRange { range, offset } => self.target_in_range(range, offset),
            Leaf::HasStraightPathToTarget => guards::has_straight_path_to_target(self, false),
            Leaf::CanReachTarget => guards::can_reach_target(self),
            // critter_guard's
            _ => false,
        }
    }
}

/// Health in fractions of `MaxHealth()`: [`Host::health`] is one; the heal itself lands after the tick.
impl rsf_ai::fsm::states::generic::HealEnv for Host {
    fn combat_health(&mut self) -> Option<(f32, f32)> {
        let since = if self.last_attacked > 0.0 { self.now as f32 - self.last_attacked } else { f32::INFINITY };
        Some((self.health, since))
    }

    fn max_health(&mut self) -> f32 {
        1.0
    }

    fn set_health(&mut self, v: f32) {
        self.health = v;
        self.heal = true;
    }
}

impl fsm::Host for Host {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();

    fn now(&self) -> f64 {
        self.now
    }

    fn value(&mut self, site: &'static str) -> f32 {
        match &mut self.forced {
            Some(f) => f.draw(&mut self.rand.0, site_name(site), crate::rand::UnityRandom::value),
            None => crate::rand::value(&mut self.rand.0, site_name(site)),
        }
    }

    fn should_refresh_fast(&mut self) -> bool {
        let player = self.target.as_ref().is_some_and(Facts::non_npc_player);
        self.parts.senses.should_refresh_fast(self.parts.sight.has_player, player)
    }

    fn on_ticked(&mut self, _dt: f32) {
        self.frog_ticked();
    }

    fn set_state_begin(&mut self, name: &str) {
        self.entry_begin(name);
    }

    fn set_state_end(&mut self) {
        self.entry_end();
    }

    fn enter(&mut self, name: &str, s: &mut Kind, _p: &()) -> Status {
        self.body(name, *s, ".OnStateEnter", 0.0)
    }

    fn update(&mut self, name: &str, s: &mut Kind, dt: f32) -> Status {
        self.body(name, *s, ".OnStateUpdate", dt)
    }

    fn exit(&mut self, name: &str, s: &mut Kind) {
        self.body(name, *s, ".OnStateExit", 0.0);
    }

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut ()) -> bool {
        self.guard(leaf)
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }
}

impl Host {
    fn body(&mut self, name: &str, kind: Kind, method: &str, dt: f32) -> Status {
        let prefab = self.parts.prefab.clone();
        if let Some(s) = self.critter_body(kind, method, prefab.states.get(name)) {
            return s;
        }
        let Some(rec) = prefab.states.get(name) else {
            // no captured State_Dead (its clips): the corpse at once, as without a clip
            if kind == Kind::Dead && method.ends_with(".OnStateEnter") {
                self.ragdoll_now = true;
            }
            return Status::NONE;
        };
        let mut bodies = std::mem::take(&mut self.parts.bodies);
        let s = bodies.run(self, rec, kind, name, method, dt);
        self.parts.bodies = bodies;
        s
    }
}
