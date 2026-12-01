//! The sense tick's detection steps on the server (rsf-ai `sense::detect`) over the world, the
//! NPC managers (hazards.rs) and the brain's own agent and navmesh.

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::animal::critter::Hearing;
use rsf_ai::hazards::HazardEnv;
use rsf_ai::math::V3;
use rsf_ai::sense::detect::{DetectEnv, Detect};
use rsf_ai::senses::{Facts, Senses};
use rsf_ai::vision::{Body, Me, Sight, SightWorld};
use rsf_nav::NavMesh;

use super::hazards::WorldHazards;
use super::sight::ServerSight;
use crate::entity::{NetId, NetIndex};

pub(super) struct ServerDetect<'w> {
    pub sight: ServerSight<'w>,
    pub agent: Option<&'w Agent>,
    pub nav: Option<&'w NavMesh>,
}

impl ServerDetect<'_> {
    fn hazards(&self) -> WorldHazards<'_> {
        WorldHazards(self.sight.world)
    }

    fn entity(&self, id: u64) -> Option<Entity> {
        self.sight.world.resource::<NetIndex>().0.get(&NetId(id)).copied()
    }
}

impl SightWorld for ServerDetect<'_> {
    fn facts(&self, id: u64) -> Option<Facts> {
        self.sight.facts(id)
    }

    fn body(&self, id: u64) -> Option<Body> {
        self.sight.body(id)
    }

    fn line_occluded(&mut self, a: V3, b: V3) -> bool {
        self.sight.line_occluded(a, b)
    }

    fn smoke_between(&self, a: V3, b: V3) -> bool {
        self.sight.smoke_between(a, b)
    }
}

impl HazardEnv for ServerDetect<'_> {
    fn now(&self) -> f64 {
        self.hazards().now()
    }

    fn draw_range(&mut self, site: &'static str, a: f32, b: f32) -> f32 {
        self.hazards().draw_range(site, a, b)
    }

    fn is_valid(&mut self, id: u64) -> bool {
        self.hazards().is_valid(id)
    }

    fn position(&mut self, id: u64) -> V3 {
        self.hazards().position(id)
    }

    fn has_on_fire_flag(&mut self, id: u64) -> bool {
        self.hazards().has_on_fire_flag(id)
    }

    fn is_open_flame_oven_on(&mut self, id: u64) -> bool {
        self.hazards().is_open_flame_oven_on(id)
    }

    fn log_issues(&self) -> bool {
        false
    }

    fn log_warning(&mut self, msg: String) {
        tracing::warn!("{msg}");
    }

    fn dropped_item_is_meat(&mut self, id: u64) -> Option<bool> {
        self.hazards().dropped_item_is_meat(id)
    }

    fn is_corpse(&mut self, id: u64) -> bool {
        self.hazards().is_corpse(id)
    }
}

impl DetectEnv for ServerDetect<'_> {
    /// Ours' Kill takes the id out of the index at once: a valid entity is never destroyed yet.
    fn destroyed(&mut self, id: u64) -> bool {
        self.entity(id).is_none()
    }

    /// port: NpcFoodManager.IsFoodImmobile — the rigidbody's `IsSleeping()`: a PhysX body's
    /// sleep flag, an `ItemBody` (ours' sphere) awake until it rests and leaves.
    /// TODO(exact): a body following recorded poses (`item_physics::track`) or with none counts as asleep.
    /// A window replay reads vanilla's own value instead (`pinned_food_immobile`).
    #[crate::probe::hit]
    fn food_immobile(&mut self, id: u64) -> bool {
        let Some(e) = self.entity(id) else { return false };
        let w = self.sight.world;
        if !(self.hazards().is_corpse(id) || self.hazards().dropped_item_is_meat(id).is_some()) {
            return false;
        }
        if let Some(on) = pinned_food_immobile(w, id) {
            return on;
        }
        #[cfg(feature = "physx")]
        if let Some(b) = w.get::<crate::item_physics::physx::PhysxBody>(e) {
            use crate::item_physics::physx::PhysxBody;
            return match *b {
                PhysxBody::Pending { asleep, .. } | PhysxBody::Live { asleep, .. } => asleep,
                PhysxBody::Left => true,
            };
        }
        w.get::<crate::item_physics::ItemBody>(e).is_none()
    }

    /// The corpse prefab's `HeadDispenser.SourceEntity` prefab's team (truth gen2.json `headDispensers`).
    fn corpse_source_team(&mut self, id: u64) -> Option<String> {
        let n = self.sight.world.get::<crate::entity::Networkable>(self.entity(id)?)?;
        self.sight.ai.corpse_teams.get(&n.prefab_id).cloned()
    }

    /// `RustNavMeshAgent.IsPositionOnNavmesh(p, out _)` of the brain's agent (none: false).
    fn on_navmesh(&mut self, p: V3) -> bool {
        let Some(a) = self.agent else { return false };
        let physics = self.sight.world.get_resource::<crate::physics::Physics>();
        let mut env = super::predator_ground::GroundEnv { physics, dt: 0.0 };
        a.is_position_on_navmesh_ws(self.nav, p, &mut env).is_some()
    }

    fn log_error(&mut self, msg: String) {
        tracing::error!("{msg}");
    }
}

/// The detection steps of one sense tick (`Sight::tick_with`'s `detect`): TickHearing (a critter's
/// `ISimpleHearingReceiver.OnHeardNoise` per noise heard), TickFoodDetection, TickFireDetection;
/// true when `onFireMelee` fired.
pub(super) fn run(d: &mut Detect, sight: &mut Sight, senses: &Senses, env: &mut ServerDetect, me: &Me, hearing: Option<&mut Hearing>) -> bool {
    let w = env.sight.world;
    super::hazards::with_read(w, |m| {
        let heard = d.tick_hearing(sight, senses, env, me, &m.noise);
        if let Some(h) = hearing {
            for n in &heard {
                h.on_heard_noise(me.now as f32, n.intensity);
            }
        }
        d.tick_food_detection(senses, env, me, &m.food);
        d.tick_fire_detection(senses, env, me, &m.fire)
    })
    .unwrap_or(false)
}

/// Vanilla's `NpcFoodManager.IsFoodImmobile(id)` at ours' Time.time from the tap's `food_immobile`
/// rows (tools/tap FoodSleepTap.cs): the latest row by now, else the first. None without rows for
/// `id` (live servers, older taps) or for an id shifted onto another prefab (`pinned_entity`): ours'
/// own body state.
/// TODO(exact): ours' PhysX sleep of the corpse rigidbody (physics-corpse-settle), not a pin.
fn pinned_food_immobile(world: &World, id: u64) -> Option<bool> {
    crate::entity::id_pins::pinned_entity(world, id)?;
    let q = world.get_resource::<crate::gather::pins::SpawnPins>()?.clocks.food_immobile.get(&id.to_string())?;
    let now = crate::determinism::start::time(world);
    q.iter().rev().find(|t| t.tt.is_some_and(|b| f32::from_bits(b) <= now)).or(q.front())?.on
}
