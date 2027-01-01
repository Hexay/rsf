//! The state bodies' leaves on the server ([`AnimalEnv`] for the brain's host): ours' agent on the
//! default navmesh, the map's layers, the montage player (its RPCs queued), the senses' target
//! (sight.rs), the bite invoke (bite.rs).

use rsf_ai::agent::DestParams;
use rsf_ai::agent::burst::Quat;
use rsf_ai::animal::env::{AnimalEnv, Gait, MontageId};
use rsf_ai::math::V3;
use rsf_ai::montage::{Clip, Montage};

use super::host::Host;

/// `Animator.StringToHash`: CRC-32 (IEEE) of the name, as an int.
pub fn anim_hash(name: &str) -> i32 {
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
    /// port: WaterLevel.GetWaterDepth (waves, volumes false) — `currentDepth` (no
    /// `WaterSystem.Collision` ignore volumes). Also stands in for `overallDepth`, which no
    /// covered class reads (waterAvoidance 0).
    #[crate::probe::hit]
    pub(super) fn depth(&self, p: V3) -> f32 {
        let Some(l) = &self.layers else { return 0.0 };
        (l.water_level(p[0], p[2]) - p[1]).max(0.0)
    }

    fn time(&self) -> f32 {
        self.now as f32
    }

    /// `PlayServer`: stops what played, starts the clock, `CL_PlayMontageDelayed`.
    fn play(&mut self, clip: &Clip, speed: f32, pause: bool) -> MontageId {
        self.play_server(clip, speed, pause, None)
    }

    /// `PlayServerAndTakeFromPool(rmData)`: `TakeFromPool` at the owner's pose (seeding the
    /// accumulators), then `PlayServer` (speed 1, pausing). A null `inPlaceAnimation` throws in
    /// vanilla's `GetAnimHash`; ours plays an empty clip.
    pub(super) fn play_root_motion_data(&mut self, data: rsf_ai::root_motion::RootMotionData) -> MontageId {
        let (p, q) = self.parts.agent.as_ref().map_or(self.pose, |a| (a.position, a.rotation));
        let mut s = rsf_ai::root_motion::PlayServerState::default();
        s.leave_pool();
        let clip = data.in_place.clone().unwrap_or(Clip { name: String::new(), length: 0.0 });
        s.initial_location = p;
        s.initial_rotation = q;
        let name = data.name.clone();
        s.rm = Some(data);
        s.seed_motion_accumulators(&mut super::host::RmCurves::of(&self.parts.prefab.curves, &name));
        self.play_server(&clip, 1.0, true, Some(Box::new(s)))
    }

    fn play_server(&mut self, clip: &Clip, speed: f32, pause: bool, rm: Option<Box<rsf_ai::root_motion::PlayServerState>>) -> MontageId {
        if let Some(c) = self.parts.current.take() {
            self.parts.clips[c].m.playing = false;
            self.montage_invokes.push(false);
            self.unpause(c);
            self.sends.push(("CL_StopMontage", Vec::new()));
        }
        self.parts.clips.push(super::Clip { m: Montage::start(clip.length, speed), pauses: pause, rm });
        let id = self.parts.clips.len() - 1;
        self.parts.current = Some(id);
        self.sends.push(("CL_PlayMontageDelayed", anim_hash(&clip.name).to_le_bytes().to_vec()));
        if pause && let Some(a) = &mut self.parts.agent {
            a.pause();
        }
        self.montage_invokes.push(true);
        id as MontageId
    }
}

impl AnimalEnv for Host {
    fn now(&self) -> f64 {
        self.now
    }

    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        match &mut self.forced {
            Some(f) => f.draw(&mut self.rand.0, site, |g| g.range(min, max)),
            None => crate::rand::range(&mut self.rand.0, site, min, max),
        }
    }

    fn draw_int(&mut self, site: &'static str, min: i32, max: i32) -> i32 {
        match &mut self.forced {
            // an empty range draws nothing, so it opens no pinned call (`rand::range_int_as`)
            Some(_) if min == max => min,
            Some(f) => f.draw(&mut self.rand.0, site, |g| g.range_int(min, max)),
            None => crate::rand::range_int(&mut self.rand.0, site, min, max),
        }
    }

    fn draw_value(&mut self, site: &'static str) -> f32 {
        match &mut self.forced {
            Some(f) => f.draw(&mut self.rand.0, site, crate::rand::UnityRandom::value),
            None => crate::rand::value(&mut self.rand.0, site),
        }
    }

    fn recorded(&mut self, site: &'static str) -> bool {
        crate::rand::recorded(&self.rand.0, site)
    }

    fn position(&mut self) -> V3 {
        self.parts.agent.as_ref().map_or(self.pose.0, |a| a.position)
    }

    /// No `Blackboard.Clear`: the basic and critter graphs keep no blackboard.
    fn roam_reset(&mut self) {
        self.parts.senses.clear_target();
        rsf_ai::fsm::states::generic::roam_heal(self, rsf_ai::fsm::states::generic::HEALS_WHEN_UNDISTURBED);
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
            self.montage_invokes.push(false);
            self.unpause(id);
            if interrupt {
                self.sends.push(("CL_StopMontage", Vec::new()));
            }
        }
    }

    fn find_target(&mut self) -> Option<u64> {
        Host::find_target(self).map(|f| f.id)
    }

    fn find_target_position(&mut self) -> Option<V3> {
        Host::find_target(self).map(|f| f.position)
    }

    // `ClearTarget()` forgets the target too
    fn clear_target(&mut self) {
        if let Some(t) = self.parts.senses.target {
            self.parts.sight.memory.remove(t);
        }
        self.parts.senses.clear_target();
        self.target = None;
    }

    fn invoke_bite(&mut self, delay: Option<f32>) {
        match delay {
            Some(d) => self.parts.bite_at = Some(self.now + f64::from(d)),
            // TODO(exact): vanilla's DoDamage() is inline here (State_AnimalBite.cs:104); unreached: research/ai/gen2fsm.md § Item (c)
            None => self.bite_now = true,
        }
    }

    fn cancel_bite(&mut self) {
        self.parts.bite_at = None;
    }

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

    fn death_hit(&mut self) -> Option<V3> {
        self.parts.death_hit
    }

    fn agent_speed(&mut self) -> f32 {
        let dying = self.parts.corpse.map(|c| c.speed);
        dying.or(self.parts.agent.as_ref().map(|a| a.desired)).unwrap_or(0.0)
    }

    fn gait_speed(&mut self, gait: Gait) -> f32 {
        let speeds = self.parts.corpse.map(|c| c.speeds).or(self.parts.agent.as_ref().map(|a| a.p.speeds));
        speeds.map_or(0.0, |s| s[gait.clamp(0, 5) as usize])
    }

    fn forward(&mut self) -> V3 {
        let q = self.parts.corpse.map_or_else(|| self.rotation(), |c| c.rotation);
        rsf_ai::math::rotate(q, [0.0, 0.0, 1.0])
    }

    fn swimming(&mut self) -> bool {
        self.swimming
    }

    fn play_root_motion(&mut self, clip: &Clip) -> MontageId {
        self.play(clip, 1.0, true)
    }

    fn invoke_ragdoll(&mut self, delay: f32) {
        self.parts.ragdoll_at = Some(self.now + f64::from(delay));
    }

    fn start_ragdoll(&mut self) {
        self.ragdoll_now = true;
    }
}
