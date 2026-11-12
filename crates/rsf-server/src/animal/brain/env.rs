//! The state bodies' leaves on the server ([`AnimalEnv`] for the brain's host): ours' agent on the
//! default navmesh, the map's layers, the montage player (its RPCs queued). Perception is not
//! ported: the senses have no target, so the target leaves answer none.

use rsf_ai::agent::DestParams;
use rsf_ai::agent::burst::Quat;
use rsf_ai::animal::env::{AnimalEnv, Gait, MontageId};
use rsf_ai::math::V3;
use rsf_ai::montage::{Clip, Montage};
use rsf_ai::rng::UnityRandom;

use super::host::Host;

/// `Animator.StringToHash`: CRC-32 (IEEE) of the name, as an int.
pub(super) fn anim_hash(name: &str) -> i32 {
    let mut c = !0u32;
    for b in name.bytes() {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c as i32
}

impl Host {
    /// `WaterLevel.GetWaterDepth(p, waves: false, volumes: false)`, approximated by the water
    /// layer over the terrain height (no ocean level, no water volumes).
    pub(super) fn depth(&self, p: V3) -> f32 {
        let Some(l) = &self.layers else { return 0.0 };
        let Some(w) = &l.water else { return 0.0 };
        (w.water_height(p[0], p[2]) - p[1]).max(0.0)
    }

    fn time(&self) -> f32 {
        self.now as f32
    }

    /// `PlayServer`: stops what played, starts the clock, `CL_PlayMontageDelayed`.
    fn play(&mut self, clip: &Clip, speed: f32, pause: bool) -> MontageId {
        if let Some(c) = self.parts.current.take() {
            self.parts.clips[c].m.playing = false;
            self.unpause(c);
        }
        self.parts.clips.push(super::Clip { m: Montage::start(clip.length, speed), pauses: pause });
        let id = self.parts.clips.len() - 1;
        self.parts.current = Some(id);
        self.sends.push(("CL_PlayMontageDelayed", anim_hash(&clip.name).to_le_bytes().to_vec()));
        if pause && let Some(a) = &mut self.parts.agent {
            a.pause();
        }
        id as MontageId
    }
}

impl AnimalEnv for Host {
    fn now(&self) -> f64 {
        self.now
    }

    fn rng(&mut self) -> &mut UnityRandom {
        &mut self.rng
    }

    fn position(&mut self) -> V3 {
        self.parts.agent.as_ref().map_or(self.pose.0, |a| a.position)
    }

    fn roam_reset(&mut self) {
        self.parts.senses.clear_target();
    }

    fn nav_position(&mut self) -> V3 {
        self.parts.agent.as_ref().map_or(self.pose.0, |a| a.next_position())
    }

    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        let (a, nav) = (self.parts.agent.as_ref()?, self.nav.as_ref()?);
        a.donut(nav, center, max_radius, min_radius, angle, count)
    }

    fn shuffled(&mut self, points: Vec<V3>) -> Option<Vec<V3>> {
        // vanilla shuffles by Environment.TickCount (wall clock): any order is one of its
        Some(points)
    }

    fn favored_terrain(&mut self, p: V3) -> bool {
        let Some(l) = &self.layers else { return false };
        let (nx, nz) = (l.normalize(p[0]), l.normalize(p[2]));
        let (topology, biome) = (self.parts.prefab.topology, self.parts.prefab.biome);
        l.topology.topology(nx, nz) & topology != 0 && (biome == 0 || l.biome.max_type(nx, nz, -1) & biome != 0)
    }

    fn water_depth(&mut self, p: V3) -> f32 {
        self.depth(p)
    }

    fn sample_position(&mut self, p: V3, max_distance: f32) -> Option<V3> {
        let (a, nav) = (self.parts.agent.as_mut()?, self.nav.as_ref()?);
        a.sample(nav, p, max_distance)
    }

    fn can_swim(&mut self) -> bool {
        self.parts.agent.as_ref().is_some_and(|a| a.p.can_swim)
    }

    fn in_water(&mut self, p: V3) -> bool {
        self.depth(p) >= 0.3
    }

    fn set_destination(&mut self, p: V3, auto_braking: bool, d: DestParams) -> bool {
        let time = self.time();
        let (Some(a), Some(nav)) = (self.parts.agent.as_mut(), self.nav.as_ref()) else { return false };
        a.set_destination_with(nav, p, auto_braking, d, time)
    }

    fn set_speed_ratio(&mut self, ratio: f32, min: Gait, max: Gait) {
        if let Some(a) = &mut self.parts.agent {
            a.set_speed_ratio(ratio, min, max);
        }
    }

    fn has_path(&mut self) -> bool {
        self.parts.agent.as_ref().is_some_and(|a| a.following)
    }

    fn reset_path(&mut self) {
        if let Some(a) = &mut self.parts.agent {
            a.reset_path();
        }
    }

    fn play_montage(&mut self, clip: &Clip, speed: f32, pause_agent: bool) -> MontageId {
        self.play(clip, speed, pause_agent)
    }

    fn montage_playing(&mut self, id: MontageId) -> bool {
        self.parts.clips.get(id as usize).is_some_and(|c| c.m.playing)
    }

    fn stop_montage(&mut self, id: MontageId, interrupt: bool) {
        let id = id as usize;
        let Some(c) = self.parts.clips.get_mut(id) else { return };
        if !c.m.playing {
            return;
        }
        c.m.playing = false;
        if self.parts.current == Some(id) {
            self.parts.current = None;
            self.unpause(id);
            if interrupt {
                self.sends.push(("CL_StopMontage", Vec::new()));
            }
        }
    }

    fn find_target(&mut self) -> Option<u64> {
        None
    }

    fn find_target_position(&mut self) -> Option<V3> {
        None
    }

    fn clear_target(&mut self) {
        self.parts.senses.clear_target();
    }

    fn invoke_bite(&mut self, _delay: Option<f32>) {}

    fn cancel_bite(&mut self) {}

    fn rotation(&mut self) -> Quat {
        self.parts.agent.as_ref().map_or(self.pose.1, |a| a.rotation)
    }

    fn set_rotation(&mut self, q: Quat) {
        if let Some(a) = &mut self.parts.agent {
            a.rotation = q;
        }
    }

    fn angular_speed(&mut self) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, |a| a.p.angular_speed)
    }

    // Death runs through `animal::on_died` (the corpse at once) until the brain owns it.
    fn death_hit(&mut self) -> Option<V3> {
        None
    }

    fn agent_speed(&mut self) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, |a| a.desired)
    }

    fn gait_speed(&mut self, gait: Gait) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, |a| a.p.speeds[gait.clamp(0, 5) as usize])
    }

    fn forward(&mut self) -> V3 {
        rsf_ai::math::rotate(self.rotation(), [0.0, 0.0, 1.0])
    }

    fn swimming(&mut self) -> bool {
        false
    }

    fn play_root_motion(&mut self, clip: &Clip) -> MontageId {
        self.play(clip, 1.0, true)
    }

    fn invoke_ragdoll(&mut self, _delay: f32) {}

    fn start_ragdoll(&mut self) {}
}

#[cfg(test)]
mod tests {
    /// The CRC-32 check value, and pinned vanilla `CL_PlayMontageDelayed` args (regress mortar-r3).
    #[test]
    fn anim_hash_is_crc32() {
        assert_eq!(super::anim_hash("123456789"), 0xCBF4_3926_u32 as i32);
        let hex = |n: &str| super::anim_hash(n).to_le_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex("idle"), "15b524dc");
        assert_eq!(hex("sleeping"), "beeb9106");
    }
}
