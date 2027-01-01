//! `rsf_ai::fsm::guards::GuardEnv` over the animal brain host: the world-reading `Trans_*` guards
//! of BasicAnimalFsm and CritterAnimalFSM run as their rsf-ai ports. The guards pass only the
//! senses' target as an id, so per-id facts read `Host::target`.

use rsf_ai::blackboard::Blackboard;
use rsf_ai::fsm::guards::GuardEnv;
use rsf_ai::math::V3;
use rsf_ai::senses::Stance;
use rsf_ai::vision::Status;

use super::host::Host;

/// The senses' target as `VisibilityStatus.isInWaterCached` reads it.
pub(crate) struct TargetWater<'a> {
    pub facts: &'a rsf_ai::senses::Facts,
    pub mounted: bool,
    pub layers: Option<&'a crate::world::layers::TerrainLayers>,
}

/// [`TargetWater`] with `WaterInfo.terrainHeight`, which only the crocodile's leaves read.
struct TargetWaterAndGround<'a> {
    water: TargetWater<'a>,
    height: &'a crate::world::height::HeightMap,
}

impl rsf_ai::vision::status::WaterProbe for TargetWaterAndGround<'_> {
    fn non_npc_player(&self) -> bool {
        self.water.non_npc_player()
    }

    fn mounted(&self) -> bool {
        self.water.mounted()
    }

    fn position(&self) -> V3 {
        self.water.position()
    }

    fn water_info(&mut self, p: V3) -> rsf_ai::vision::status::WaterInfo {
        rsf_ai::vision::status::WaterInfo { terrain_height: self.height.height(p[0], p[2]), ..self.water.water_info(p) }
    }
}

impl rsf_ai::vision::status::WaterProbe for TargetWater<'_> {
    fn non_npc_player(&self) -> bool {
        self.facts.non_npc_player()
    }

    fn mounted(&self) -> bool {
        self.mounted
    }

    fn position(&self) -> V3 {
        self.facts.position
    }

    /// `WaterLevel.GetWaterInfo(p, waves: false, volumes: false)`: `currentDepth = Max(0, level - y)`
    /// (water_level_port.rs `get_water_info`; ignore volumes: its TODO).
    fn water_info(&mut self, p: V3) -> rsf_ai::vision::status::WaterInfo {
        // No reader but the crocodile's: TargetWaterAndGround
        let terrain_height = 0.0;
        let Some(l) = self.layers else { return rsf_ai::vision::status::WaterInfo { current_depth: 0.0, surface_level: 0.0, terrain_height } };
        let level = l.water_level(p[0], p[2]);
        let current_depth = crate::math::mathf::max(0.0, level - p[1]);
        rsf_ai::vision::status::WaterInfo { current_depth, surface_level: level, terrain_height }
    }
}

/// No Gen2 animal host keeps a `BlackboardComponent`.
static NO_BLACKBOARD: Blackboard = Blackboard { facts: Vec::new() };

impl Host {
    fn target_of(&self, id: u64) -> Option<&rsf_ai::senses::Facts> {
        self.target.as_ref().filter(|f| f.id == id)
    }

    fn owner_pos(&self) -> V3 {
        self.parts.agent.as_ref().map_or(self.pose.0, |a| a.position)
    }
}

impl GuardEnv for Host {
    fn find_target(&mut self) -> Option<u64> {
        Host::find_target(self).map(|f| f.id)
    }

    fn find_target_position(&mut self) -> Option<V3> {
        Host::find_target(self).map(|f| f.position)
    }

    fn visibility_status(&mut self, id: u64) -> Option<Status> {
        if !self.parts.senses.can_target(self.target_of(id), self.now) {
            return None;
        }
        self.parts.sight.memory.get(id).cloned()
    }

    /// `status.isInWaterCached` on the target's memory entry (the guards read it after
    /// `GetVisibilityStatus`): rsf-ai `Status::is_in_water_cached`.
    fn is_in_water_cached(&mut self, id: u64) -> bool {
        let Some(facts) = self.target.as_ref().filter(|f| f.id == id) else { return false };
        let water = TargetWater { facts, mounted: self.target_mounted, layers: self.layers.as_ref() };
        let mut probe = TargetWaterAndGround { water, height: &self.height };
        let now = self.now;
        self.parts.sight.memory.get_mut(id).is_some_and(|st| st.is_in_water_cached(&mut probe, now))
    }

    fn stance_toward(&mut self, id: u64) -> Stance {
        self.target_of(id).map_or(Stance::Ignore, |f| self.parts.senses.stance_toward(f, self.now))
    }

    fn non_npc_player(&self, id: u64) -> bool {
        self.target_of(id).is_some_and(rsf_ai::senses::Facts::non_npc_player)
    }

    fn position(&self, id: u64) -> V3 {
        self.target_of(id).map_or([0.0; 3], |f| f.position)
    }

    fn owner_position(&self) -> V3 {
        self.owner_pos()
    }

    fn owner_forward(&self) -> V3 {
        let q = self.parts.agent.as_ref().map_or(self.pose.1, |a| a.rotation);
        rsf_ai::math::rotate(q, [0.0, 0.0, 1.0])
    }

    fn in_safe_zone(&self, id: u64) -> bool {
        self.target_of(id).is_some_and(|f| f.in_safe_zone)
    }

    // The leaves below are not in BasicAnimalFsm or CritterAnimalFSM: no host state behind them.
    fn owner_in_safe_zone(&self) -> bool {
        false
    }

    fn has_player_spoken_near(&self, _player: u64) -> bool {
        false
    }

    fn find_fire(&mut self) -> Option<u64> {
        None
    }

    fn find_food(&mut self) -> Option<u64> {
        None
    }

    fn coarse_distance_to_shore(&self, _p: V3) -> f32 {
        0.0
    }

    fn mount_protects_from_animals(&self, _player: u64) -> Option<bool> {
        None
    }

    fn is_wounded(&self, _player: u64) -> bool {
        false
    }

    fn agent_can_swim(&self) -> bool {
        self.parts.agent.as_ref().is_some_and(|a| a.p.can_swim)
    }

    fn agent_is_swimming(&self) -> bool {
        self.swimming
    }

    fn water_depth(&self, p: V3) -> f32 {
        self.depth(p)
    }

    fn health_fraction(&self, _id: u64) -> Option<f32> {
        None
    }

    fn owner_health_fraction(&self) -> Option<f32> {
        Some(self.health)
    }

    fn initial_allies(&mut self) -> Vec<u64> {
        Vec::new()
    }

    fn ally_has_target(&mut self, _ally: u64) -> bool {
        false
    }

    fn agent_has_straight_path_to(&mut self, _p: V3) -> bool {
        false
    }

    fn agent_raycast(&mut self, p: V3) -> bool {
        match (&self.parts.agent, &self.nav) {
            (Some(a), Some(nav)) => a.raycast_hits(nav, p),
            _ => true,
        }
    }

    fn agent_can_reach(&mut self, p: V3) -> bool {
        match (&mut self.parts.agent, &self.nav) {
            (Some(a), Some(nav)) => a.can_reach(nav, p, false),
            _ => false,
        }
    }

    fn blackboard(&self) -> &Blackboard {
        &NO_BLACKBOARD
    }
}
