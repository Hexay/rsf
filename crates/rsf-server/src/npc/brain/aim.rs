//! The movement tick's aim: `NPCPlayerNavigator.ApplyFacingDirectionOverride` /
//! `GetAimDirection` / `TargetAimPositionOffset` and `HumanNPC.SetAimDirection` with the held
//! gun's `BaseProjectile.ModifyAIAim` sway.

use rsf_ai::math::{V3, inverse_lerp, magnitude, normalized, sub};

use super::arms::held;
use super::host::pv;
use super::{Facing, Live};
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::player::flags::SLEEPING;
use crate::truth::Prefabs;

impl Live<'_> {
    /// port: NPCPlayerNavigator.ApplyFacingDirectionOverride
    /// The direction `SetAimDirection` gets this tick: the override's, else (`None`) the agent's
    /// desired velocity on a NavMesh move. `None`: no aim set (a destroyed facing entity too).
    #[crate::probe::hit]
    pub(super) fn facing_aim(&self, velocity: Option<V3>) -> Option<V3> {
        match self.b.facing {
            Facing::None => velocity.filter(|&v| magnitude(v) > 0.0).map(normalized),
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
    fn aim_position_offset(&self, t: bevy_ecs::entity::Entity, pos: V3) -> V3 {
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
    /// Unmounted, unparented. Gotcha: the sway is added to the direction vector as if it were
    /// Euler angles. The eyes' `Lerp` by `(Time.time - lastAimSetTime) · 25` is complete at the
    /// movement tick's 0.1 s, so the eyes take the look rotation outright.
    #[crate::probe::hit]
    pub(super) fn set_aim_direction(&self, aim: V3) -> Option<V3> {
        if aim == [0.0; 3] {
            return None;
        }
        Some(normalized(self.modify_ai_aim(aim)))
    }

    /// port: BaseProjectile.ModifyAIAim
    /// With `HumanNPC.GetAimSwayScalar` (fades 1 → 0 over 1–3 s after the last shot).
    #[crate::probe::hit]
    fn modify_ai_aim(&self, mut aim: V3) -> V3 {
        let Some(gun) = held(self.w, self.e).filter(|&g| self.w.get::<crate::guns::magazine::Magazine>(g).is_some()) else { return aim };
        let Some(f) = self.w.get::<Networkable>(gun).and_then(|n| self.w.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.ai_attack) else { return aim };
        let (time, dt) = (self.now(), self.w.resource::<crate::sim::SimTime>().delta);
        let scalar = 1.0 - inverse_lerp(1.0, 3.0, time - self.b.fire.last_gun_shot_time);
        let n = time * (f.aim_sway_speed * 1.0 + f.ai_aim_sway_offset);
        let s = f64::from(time * 2.0).sin() as f32;
        let fade = if s < 0.0 { 1.0 - (s.abs() / 1.0).clamp(0.0, 1.0) } else { 1.0 };
        let amount = (f.aim_sway * 1.0 + f.ai_aim_sway_offset) * 1.0 * fade * scalar;
        aim[1] += (rsf_io::perlin::perlin_noise(n, n) - 0.5) * amount * dt;
        aim[0] += (rsf_io::perlin::perlin_noise(n + 0.1, n + 0.2) - 0.5) * amount * dt;
        aim
    }
}
