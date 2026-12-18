//! The sea graphs' (`JellyfishFSM`, `SeaTurtleFSM`) env on [`Predator`]: the owner `SwimmingNPC`'s
//! `destination` and water queries over the tick's world, and `SwimmingNPCFSM`'s / `SeaTurtleFSM`'s
//! own guards. Flag writes queue on the host (landed after the tick, as a critter's).

use rsf_ai::animal::critter_fsm::ConnectionsEnv;
use rsf_ai::animal::sea_states::TurtleEnv;
use rsf_ai::animal::swimming_fsm::SwimFsmEnv;
use rsf_ai::animal::water::SwimEnv;
use rsf_ai::fsm::states::StateEnv;
use rsf_ai::fsm::states::attack::CombatEnv;
use rsf_ai::math::V3;
use rsf_ai::predator::Leaf;

use super::host::Host;
use super::predator::Predator;
use crate::animal::swimming::{self, Swim};
use crate::base::flags::{self, RESERVED8};
use crate::math::Vec3;
use crate::rand::UnityRandom;

fn v(p: V3) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

impl Host {
    /// `Random.insideUnitCircle` at `site` (two draws).
    pub(super) fn draw_inside_unit_circle(&mut self, site: &str) -> [f32; 2] {
        let (x, y) = match &mut self.forced {
            Some(f) => f.draw(&mut self.rand.0, site, UnityRandom::inside_unit_circle),
            None => crate::rand::inside_unit_circle(&mut self.rand.0, site),
        };
        [x, y]
    }
}

impl Predator {
    /// The sea graphs' own leaves; None = not one.
    pub(super) fn sea_guard(&mut self, leaf: &mut Leaf) -> Option<bool> {
        let now = self.host.now as f32;
        Some(match leaf {
            Leaf::NoPlayerConnectionsInRange(n) => {
                let at = self.host.pose.0;
                n.evaluate(self, now, at)
            }
            Leaf::RecentlyHurt { threshold } => recently_hurt(now, self.host.last_attacked, *threshold),
            // TODO(exact): SeaTurtle.OnHeardNoise (NpcNoiseManager hearing): lastLoudNoise stays ServerInit's 100 s
            Leaf::LoudNoiseNearby => false,
            _ => return None,
        })
    }
}

/// port: Rust.Ai.Gen2.SeaTurtleFSM+Trans_RecentlyHurt.EvaluateInternal
#[crate::probe::hit]
fn recently_hurt(now: f32, last_attacked: f32, threshold: f32) -> bool {
    last_attacked > 0.0 && now - last_attacked < threshold
}

impl ConnectionsEnv for Predator {
    fn has_close_connections(&mut self, p: V3, radius: f32) -> bool {
        self.world.as_ref().is_some_and(|w| crate::entity::close_connections::has_close_connections(w, v(p), radius))
    }
}

impl SwimEnv for Predator {
    fn set_flag_networked(&mut self, flag: u32, value: bool) {
        self.host.flags.push((flag as i32, value));
    }

    fn overall_water_depth(&mut self, point: V3) -> f32 {
        self.world.as_ref().map_or(0.0, |w| swimming::water_depth_with(w, self.host.layers.as_ref(), v(point)))
    }
}

impl SwimFsmEnv for Predator {
    fn time(&mut self) -> f32 {
        self.host.now as f32
    }

    fn position(&mut self) -> V3 {
        self.host.pose.0
    }

    fn destination(&mut self) -> V3 {
        let d = self.world.as_ref().and_then(|w| w.get::<Swim>(self.me)).map(|s| s.destination).unwrap_or_default();
        [d.x, d.y, d.z]
    }

    fn set_destination(&mut self, p: V3) {
        if let Some(mut s) = self.world.as_mut().and_then(|w| w.get_mut::<Swim>(self.me)) {
            s.destination = v(p);
        }
    }

    fn water_clamp(&mut self, p: V3) -> V3 {
        let c = self.world.as_ref().map_or(v(p), |w| swimming::water_clamp_with(w, self.host.layers.as_ref(), v(p)));
        [c.x, c.y, c.z]
    }

    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        StateEnv::range(self, site, min, max)
    }

    fn inside_unit_circle(&mut self, site: &'static str) -> [f32; 2] {
        self.host.draw_inside_unit_circle(super::host::site_name(site))
    }

    fn water_and_terrain_surface(&mut self, p: V3) -> (f32, f32) {
        self.world.as_ref().map_or((0.0, 0.0), |w| swimming::water_and_terrain_surface(w, self.host.layers.as_ref(), v(p)))
    }

    // TODO(exact): TerrainTexturing.GetCoarseVectorToShore; the host holds no shore map
    fn coarse_vector_to_shore(&mut self, _p: V3) -> Option<(V3, f32)> {
        None
    }
}

impl TurtleEnv for Predator {
    fn flee_target_position(&mut self) -> Option<V3> {
        StateEnv::find_target_position(self)
    }

    fn blackboard_remove(&mut self, key: &'static str) {
        self.blackboard.remove(key);
    }

    fn is_fleeing(&mut self) -> bool {
        match self.host.flags.iter().rev().find(|(f, _)| *f == RESERVED8) {
            Some(&(_, on)) => on,
            None => self.world.as_ref().is_some_and(|w| flags::has(w, self.me, RESERVED8)),
        }
    }

    fn set_fleeing(&mut self, on: bool) {
        self.set_flag_networked(RESERVED8 as u32, on);
    }

    fn forward(&mut self) -> V3 {
        CombatEnv::owner_forward(self)
    }

    fn right(&mut self) -> V3 {
        CombatEnv::owner_right(self)
    }
}
