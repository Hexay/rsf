//! The world reads behind the livestock env (env.rs): other entities, physics, terrain and the
//! agent's navmesh. Nothing here writes.

use rsf_ai::livestock::footprint::{self, Footprint};
use rsf_ai::math::{self, V3};
use rsf_physics::Vec3 as PVec3;

use super::env_owner::entity_of;
use super::host::Ls;
use crate::entity::bounds;
use crate::entity::colliders::owner;
use crate::entity::player::Player;
use crate::entity::{NetId, Transform};
use crate::physics::game_overloads_port as phys;
use crate::physics::game_port::TriggerInteraction;

pub(super) fn p3(v: V3) -> PVec3 {
    rsf_physics::v3(v[0], v[1], v[2])
}

fn v3(p: PVec3) -> V3 {
    [p.x, p.y, p.z]
}

impl Ls {
    pub(super) fn w_center_point(&mut self, id: u64) -> Option<V3> {
        let w = self.world();
        entity_of(w, id).map(|e| v3(bounds::center_point(w, e)))
    }

    pub(super) fn w_closest_point(&mut self, id: u64, p: V3) -> Option<V3> {
        let w = self.world();
        entity_of(w, id).map(|e| v3(bounds::closest_point(w, e, p3(p))))
    }

    pub(super) fn w_parent(&mut self, id: u64) -> Option<u64> {
        let w = self.world();
        let p = w.get::<bevy_ecs::hierarchy::ChildOf>(entity_of(w, id)?)?.parent();
        w.get::<crate::entity::Networkable>(p).map(|n| n.id.0)
    }

    pub(super) fn w_is_player(&mut self, id: u64) -> bool {
        let w = self.world();
        entity_of(w, id).is_some_and(|e| w.get::<Player>(e).is_some())
    }

    pub(super) fn w_is_combat(&mut self, id: u64) -> bool {
        let w = self.world();
        entity_of(w, id).is_some_and(|e| w.get::<crate::combat::hurt::Combat>(e).is_some())
    }

    pub(super) fn w_safe_zone(&mut self, p: V3) -> bool {
        crate::spawn::checks_port::is_in_safe_zone(self.world(), p3(p))
    }

    // TODO(exact): vanilla's order is BaseEntity.Query's grid order; ours is the world's
    pub(super) fn w_players_in_sphere(&mut self, centre: V3, radius: f32) -> Vec<u64> {
        let w = self.world();
        let Some(ix) = w.get_resource::<crate::entity::NetIndex>() else { return Vec::new() };
        let mut out: Vec<u64> = ix
            .0
            .iter()
            .filter(|(_, e)| w.get::<Player>(**e).is_some())
            .filter_map(|(id, e)| w.get::<Transform>(*e).map(|t| (id.0, [t.position.x, t.position.y, t.position.z])))
            .filter(|(_, p)| math::distance(*p, centre) <= radius)
            .map(|(id, _)| id)
            .collect();
        out.sort_unstable();
        out
    }

    pub(super) fn w_check_sphere(&mut self, p: V3, radius: f32, mask: i32) -> bool {
        phys::check_sphere_realm(self.world(), p3(p), radius, mask, TriggerInteraction::UseGlobal)
    }

    pub(super) fn w_line_of_sight(&mut self, a: V3, b: V3, mask: i32, ignore: u64) -> bool {
        phys::line_of_sight(self.world(), p3(a), p3(b), mask, Some(owner(NetId(ignore))))
    }

    /// The replay spawns vanilla's areas (overgrazed.rs pins), so the world holds vanilla's.
    pub(super) fn w_overgrazed(&mut self, p: V3) -> bool {
        crate::livestock::overgrazed::is_overgrazed_read(self.world(), crate::math::Vec3 { x: p[0], y: p[1], z: p[2] })
    }

    pub(super) fn w_footprints(&mut self, around: V3) -> Vec<Footprint> {
        let mut out = Vec::new();
        let (_, mut e) = self.owner();
        footprint::gather_resting_footprints(&mut e, around, &mut out);
        out
    }

    pub(super) fn w_footprint_for(&mut self, destination: V3, stopping: f32) -> Footprint {
        let id = self.id;
        let (_, mut e) = self.owner();
        footprint::resting_footprint_for(&mut e, id, destination, stopping)
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.FindFoodTroughs
    /// port: Rust.Ai.Gen2.LivestockAnimal.FindDrinkBarrels
    #[crate::probe::hit]
    pub(super) fn w_deployables(&mut self, class: &str, mut usable: impl FnMut(&mut Self, u64) -> bool) -> Vec<u64> {
        let r = self.own.params.consume_search_radius;
        if r <= 0.0 {
            return Vec::new();
        }
        let centre = rsf_ai::animal::env::AnimalEnv::position(&mut self.h);
        let mut found = crate::livestock::feed::in_sphere(self.world(), class, p3(centre), r);
        found.retain(|&id| usable(self, id));
        found
    }

    /// port: Rust.Ai.Gen2.LivestockAnimal.IsDrinkableShore
    #[crate::probe::hit]
    pub(super) fn w_drinkable_shore(&mut self, p: V3) -> bool {
        if !self.w_topology(p, crate::liquid::water::FRESH_TOPOLOGY) {
            return false;
        }
        let depth = rsf_ai::animal::env::AnimalEnv::water_depth(self, p);
        depth >= self.own.params.min_standing_water_depth && depth <= self.own.params.max_standing_water_depth
    }

    pub(super) fn w_on_navmesh(&mut self) -> bool {
        let (Some(a), Some(nav)) = (self.h.parts.agent.as_mut(), self.h.nav.as_ref()) else { return false };
        a.is_on_navmesh(nav)
    }

    pub(super) fn w_can_reach(&mut self, p: V3) -> bool {
        rsf_ai::fsm::guards::GuardEnv::agent_can_reach(&mut self.h, p)
    }

    fn norm(&self, p: V3) -> Option<(f32, f32)> {
        self.h.layers.as_ref().map(|l| (l.normalize(p[0]), l.normalize(p[2])))
    }

    pub(super) fn w_topology(&mut self, p: V3, topology: i32) -> bool {
        let Some((x, z)) = self.norm(p) else { return false };
        self.h.layers.as_ref().is_some_and(|l| l.topology.topology(x, z) & topology != 0)
    }

    pub(super) fn w_splat(&mut self, p: V3, splats: i32) -> bool {
        let Some((x, z)) = self.norm(p) else { return false };
        self.h.layers.as_ref().is_some_and(|l| l.splat.max_type(x, z, -1) & splats != 0)
    }

    pub(super) fn w_biome(&mut self, p: V3, biomes: i32) -> bool {
        let Some((x, z)) = self.norm(p) else { return false };
        self.h.layers.as_ref().is_some_and(|l| l.biome.max_type(x, z, -1) & biomes != 0)
    }
}
