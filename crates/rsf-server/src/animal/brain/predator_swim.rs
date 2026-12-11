//! The sea predators' `SwimmingNPC` owner (jellyfish, sea turtles) for their state bodies: the
//! swim destination ([`crate::animal::swimming::Swim`]), water, flags and draws over the tick's
//! world. Outside an FSM tick (no world) every write is dropped and reads see the host's pose.

use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::animal::sea_turtle::TurtleFleeEnv;
use rsf_ai::animal::swimming_fsm::SwimFsmEnv;
use rsf_ai::animal::water::SwimEnv;
use rsf_ai::fsm::states::attack::CombatEnv;
use rsf_ai::fsm::states::generic::DriftEnv;
use rsf_ai::math::V3;

use super::predator::Predator;
use crate::animal::swimming::{Swim, water_and_terrain, water_clamp, water_depth};
use crate::base::flags::RESERVED8;
use crate::entity::Transform;
use crate::math::Vec3;

fn v(p: V3) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

/// `HasCloseConnections` at the owner's position, for `Trans_NoPlayerConnectionsInRange`.
impl rsf_ai::animal::critter_fsm::ConnectionsEnv for Predator {
    fn has_close_connections(&mut self, p: V3, radius: f32) -> bool {
        self.world.as_ref().is_some_and(|w| crate::entity::close_connections::has_close_connections(w, v(p), radius))
    }
}

impl Predator {
    /// SwimmingNPCFSM's `Trans_NoPlayerConnectionsInRange` (rsf-ai's `NoPlayerConnections::evaluate`).
    pub(super) fn no_players_in_range(&mut self, n: &mut rsf_ai::animal::critter_fsm::NoPlayerConnections) -> bool {
        let (now, owner) = (self.host.now as f32, self.swim_position());
        n.evaluate(self, now, owner)
    }

    fn swim_position(&self) -> V3 {
        let t = self.world.as_ref().and_then(|w| w.get::<Transform>(self.me));
        t.map_or(self.host.pose.0, |t| [t.position.x, t.position.y, t.position.z])
    }

    fn with_swim(&mut self, f: impl FnOnce(&mut Swim)) {
        if let Some(mut s) = self.world.as_mut().and_then(|w| w.get_mut::<Swim>(self.me)) {
            f(&mut s);
        }
    }

    /// The flag as the owner has it now: this tick's queued changes over the entity's.
    fn flag_now(&self, flag: i32) -> bool {
        match self.host.flags.iter().rev().find(|(f, _)| *f == flag) {
            Some(&(_, on)) => on,
            None => self.world.as_ref().is_some_and(|w| crate::entity::state_port::has_flag(w, self.me, flag)),
        }
    }
}

impl SwimEnv for Predator {
    fn set_flag_networked(&mut self, flag: u32, value: bool) {
        self.host.flags.push((flag as i32, value));
    }

    fn overall_water_depth(&mut self, point: V3) -> f32 {
        self.world.as_ref().map_or(0.0, |w| water_depth(w, v(point)))
    }
}

impl SwimFsmEnv for Predator {
    fn time(&mut self) -> f32 {
        self.host.now as f32
    }

    fn position(&mut self) -> V3 {
        self.swim_position()
    }

    fn destination(&mut self) -> V3 {
        let s = self.world.as_ref().and_then(|w| w.get::<Swim>(self.me)).map(|s| s.destination);
        s.map_or_else(|| self.swim_position(), |d| [d.x, d.y, d.z])
    }

    fn set_destination(&mut self, p: V3) {
        self.with_swim(|s| s.destination = v(p));
    }

    fn water_clamp(&mut self, p: V3) -> V3 {
        let Some(w) = self.world.as_ref() else { return p };
        let c = water_clamp(w, self.me, v(p));
        [c.x, c.y, c.z]
    }

    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        AnimalEnv::draw_range(&mut self.host, super::host::site_name(site), min, max)
    }

    fn inside_unit_circle(&mut self, site: &'static str) -> [f32; 2] {
        let h = &mut self.host;
        let (x, y) = match &mut h.forced {
            Some(f) => f.draw(&mut h.rand.0, site, crate::rand::UnityRandom::inside_unit_circle),
            None => crate::rand::inside_unit_circle(&mut h.rand.0, site),
        };
        [x, y]
    }

    fn water_and_terrain_surface(&mut self, p: V3) -> (f32, f32) {
        self.world.as_ref().map_or((0.0, 0.0), |w| water_and_terrain(w, v(p)))
    }

    // TODO(exact): TerrainTexturing.GetCoarseVectorToShore; the host holds no shore map (as predator_hunt.rs)
    fn coarse_vector_to_shore(&mut self, _p: V3) -> Option<(V3, f32)> {
        None
    }
}

impl DriftEnv for Predator {
    fn time(&self) -> f32 {
        self.host.now as f32
    }

    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        SwimFsmEnv::draw_range(self, site, min, max)
    }

    /// `swimmer.destination = swimmer.transform.position`.
    fn hold_swimmer_here(&mut self) -> bool {
        let p = self.swim_position();
        let Some(w) = self.world.as_ref() else { return false };
        if w.get::<Swim>(self.me).is_none() {
            return false;
        }
        self.with_swim(|s| s.destination = v(p));
        true
    }
}

impl TurtleFleeEnv for Predator {
    fn find_target_position(&mut self) -> Option<V3> {
        AnimalEnv::find_target_position(&mut self.host)
    }

    fn blackboard_remove(&mut self, key: &'static str) {
        self.blackboard.remove(key);
    }

    fn forward(&mut self) -> V3 {
        CombatEnv::owner_forward(self)
    }

    fn right(&mut self) -> V3 {
        CombatEnv::owner_right(self)
    }

    fn is_fleeing(&mut self) -> bool {
        self.flag_now(RESERVED8)
    }

    fn set_fleeing(&mut self, fleeing: bool) {
        self.set_flag_networked(RESERVED8 as u32, fleeing);
    }
}
