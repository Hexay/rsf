//! The movement tick's aim: `NPCPlayerNavigator.ApplyFacingDirectionOverride` /
//! `GetAimDirection` / `TargetAimPositionOffset` and `HumanNPC.SetAimDirection` with the held
//! gun's `BaseProjectile.ModifyAIAim` sway.

use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use rsf_ai::math::{V3, inverse_lerp, magnitude, normalized, sub};
use rsf_physics::{Quat, Vec3, v3};

use super::arms::held;
use super::host::pv;
use super::Live;
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::player::flags::SLEEPING;
use crate::math::unity::{lerp, look_rotation, rotate};
use crate::truth::Prefabs;

/// `BaseNavigator`'s facing override.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) enum Facing {
    #[default]
    None,
    Entity(u64),
    Direction(V3),
}

/// `PlayerEyes.bodyRotation` (unparented: `eyes.rotation`), `HumanNPC.lastAimSetTime`,
/// `modelState.aiming`.
#[derive(Clone, Copy)]
pub(crate) struct Eyes {
    pub rotation: Quat,
    pub last_set: f32,
    pub aiming: bool,
}

impl Eyes {
    /// `BasePlayer.ServerInit`: `eyes.bodyRotation = transform.rotation`, then the `SetParent`s before
    /// the brain attached.
    pub(super) fn of(world: &World, e: Entity) -> Self {
        let parent = world.get::<crate::weapons::world_object::Parented>(e).map(|p| p.parent);
        let rotation = crate::entity::body_facing::re_expressed(world, crate::entity::bounds::rotation_of(world, e), None, parent);
        Eyes { rotation, last_set: 0.0, aiming: false }
    }
}

impl Live<'_> {
    /// port: NPCPlayerNavigator.ApplyFacingDirectionOverride
    /// The direction `SetAimDirection` gets this tick: the override's, else (`None`) the move's
    /// (`UpdatePositionAndRotation`). `None`: no aim set (a destroyed facing entity too).
    #[crate::probe::hit]
    pub(super) fn facing_aim(&self, heading: Option<V3>) -> Option<V3> {
        match self.b.facing {
            Facing::None => heading,
            Facing::Direction(d) => Some(d),
            Facing::Entity(id) => {
                let t = self.ent(id)?;
                let tp = self.w.get::<crate::entity::Transform>(t).map(|x| pv(x.position.into()))?;
                let me = self.me();
                let flat = [tp[0] - me[0], 0.0, tp[2] - me[2]];
                if magnitude(flat) <= 0.75 {
                    return Some(normalized(flat));
                }
                Some(normalized(sub(self.aim_position_offset(t, tp), self.eyes())))
            }
        }
    }

    /// port: NPCPlayerNavigator.TargetAimPositionOffset
    #[crate::probe::hit]
    fn aim_position_offset(&self, t: Entity, pos: V3) -> V3 {
        let Some(p) = self.w.get::<Player>(t) else {
            return pv(crate::entity::bounds::center_point(self.w, t));
        };
        if p.flags & SLEEPING != 0 || crate::combat::wounded::is_wounded(self.w, t) {
            return [pos[0], pos[1] + 0.1, pos[2]];
        }
        let eyes = pv(crate::entity::bounds::eyes_position(self.w, t));
        [eyes[0], eyes[1] - 0.15, eyes[2]]
    }

    /// port: HumanNPC.SetAimDirection
    /// Unmounted; parented: [`Live::parented_aim`]. Else `eyes.rotation = Lerp(eyes.rotation, LookRotation(aim,
    /// transform.up), dt · 25)`. Gotcha: `transform.up` carries the last aim's pitch, so yaw turns
    /// while pitched leave a roll that persists (vanilla's s1 eyes roll up to 20°). Scarecrows
    /// run `NPCPlayer.SetAimDirection`: world up, no Lerp, unscaled sway. Returns the new
    /// `ServerRotation`.
    #[crate::probe::hit]
    pub(super) fn set_aim_direction(&mut self, aim: V3) -> Option<Quat> {
        if aim == [0.0; 3] {
            return None;
        }
        let now = self.now();
        let dt = now - self.b.eyes.last_set;
        self.b.eyes.last_set = now;
        let scarecrow = crate::npc::is_scarecrow(self.w, self.e);
        let sway = if scarecrow { 1.0 } else { 1.0 - inverse_lerp(1.0, 3.0, now - self.b.fire.last_gun_shot_time) };
        let a = self.modify_ai_aim(aim, sway);
        let a = v3(a[0], a[1], a[2]);
        let q = if scarecrow {
            look_rotation(a, Vec3::UP)
        } else if let Some(parent) = self.parent() {
            self.parented_aim(parent, a, dt * 25.0)
        } else {
            let up = rotate(crate::entity::bounds::rotation_of(self.w, self.e), Vec3::UP);
            lerp(self.b.eyes.rotation, look_rotation(a, up), dt * 25.0)
        };
        self.b.eyes.rotation = q;
        if tracing::enabled!(target: "rsf_server::npc", tracing::Level::TRACE) {
            let (f, d) = { let t = self.w.resource::<crate::sim::SimTime>(); (t.frame, t.delta) };
            tracing::trace!(target: "rsf_server::npc", "npc aim f{f} {} t {now} dt {d} in {aim:?} out {a:?} q {q:?}", self.uid);
        }
        Some(q)
    }

    /// port: BaseProjectile.ModifyAIAim
    #[crate::probe::hit]
    fn modify_ai_aim(&self, mut aim: V3, sway: f32) -> V3 {
        let Some(gun) = held(self.w, self.e).filter(|&g| self.w.get::<crate::guns::magazine::Magazine>(g).is_some()) else { return aim };
        let Some(f) = self.w.get::<Networkable>(gun).and_then(|n| self.w.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.ai_attack) else { return aim };
        let (time, dt) = (self.now(), self.w.resource::<crate::sim::SimTime>().delta);
        let n = time * (f.aim_sway_speed * 1.0 + f.ai_aim_sway_offset);
        let s = f64::from(time * 2.0).sin() as f32;
        let fade = if s < 0.0 { 1.0 - (s.abs() / 1.0).clamp(0.0, 1.0) } else { 1.0 };
        let amount = (f.aim_sway * 1.0 + f.ai_aim_sway_offset) * 1.0 * fade * sway;
        aim[1] += (rsf_io::perlin::perlin_noise(n, n) - 0.5) * amount * dt;
        aim[0] += (rsf_io::perlin::perlin_noise(n + 0.1, n + 0.2) - 0.5) * amount * dt;
        aim
    }
}
