//! The crocodile's hold on the world around it: the corpse it drags to the water and the twig
//! foundation it breaks under a player ([`PreyEnv`], [`BreakEnv`] on [`Predator`]).

use bevy_ecs::prelude::*;
use rsf_ai::fsm::states::StateEnv;
use rsf_ai::fsm::states::attack::CombatEnv;
use rsf_ai::fsm::states::croc_prey::{BreakEnv, PreyEnv, dragged_position};
use rsf_ai::fsm::states::hunt_env::HuntEnv;
use rsf_ai::math::{self, V3};
use rsf_physics::{Vec3, v3};

use super::predator::Predator;
use super::predator_env::Effect;
use super::{Brain, Graph};
use crate::base::flags::RESERVED3;
use crate::building::block::{Block, Decay};
use crate::building::{defs::grade, manager::BuildingManager, vis};
use crate::combat::health_port::is_dead;
use crate::entity::{NetId, NetIndex, Networkable, bounds};

/// `Layers.Mask.Construction`.
const CONSTRUCTION: i32 = 1 << 21;

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn arr(v: Vec3) -> V3 {
    [v.x, v.y, v.z]
}

/// port: Rust.Ai.Gen2.State_CrocBreakFoundation.FindBuildingBlockNearby
/// TODO(exact): `Vis.Entities`' order (PhysX's) when the trace finds no block and several are near.
#[crate::probe::hit]
fn building_block_nearby(world: &World, at: Vec3) -> Option<Entity> {
    let physics = world.get_resource::<crate::physics::Physics>()?;
    let block = |e: &Entity| world.get::<Block>(*e).is_some();
    let (radius, lift) = (rsf_antihack::PLAYER_RADIUS, rsf_antihack::PLAYER_RADIUS * 1.5);
    let hit = physics.game().trace(at + v3(0.0, lift, 0.0), v3(0.0, -1.0, 0.0), radius, 2.0 + lift, CONSTRUCTION, None);
    let under = hit.and_then(|h| vis::entity_of(world, h.owner)).filter(block);
    under.or_else(|| vis::entities(world, physics, at, 4.0, CONSTRUCTION).into_iter().find(block))
}

/// port: Rust.Ai.Gen2.State_CrocBreakFoundation.FindNearestTwigFoundationOnTargetBuilding
/// (`maxDistance` null, as both callers pass.)
#[crate::probe::hit]
pub(super) fn nearest_twig_foundation(world: &World, owner: Entity, player: Entity) -> Option<Entity> {
    let block = building_block_nearby(world, bounds::position(world, player)?)?;
    let from = bounds::position(world, owner)?;
    let id = world.get::<Decay>(block)?.building_id;
    let mut nearest: Option<(Entity, f32)> = None;
    for &b in world.resource::<BuildingManager>().members(id) {
        let twig = world.get::<Block>(b).is_some_and(|b| b.grade == grade::TWIGS);
        if !twig || crate::children::parent_of(world, b).is_some() {
            continue;
        }
        let name = crate::entity::networkable_port::short_prefab_name(world, b);
        if !matches!(name.as_str(), "foundation" | "foundation.triangle") {
            continue;
        }
        let d = bounds::distance(world, b, from);
        if nearest.is_none_or(|(_, n)| d < n) {
            nearest = Some((b, d));
        }
    }
    nearest.map(|(b, _)| b)
}

/// The `State_BringFoodBackToWater`s' fixed-time actions, once per fixed step before the physics.
/// TODO(exact): their order among the step's other fixed-time actions.
pub fn drag_corpses(world: &mut World) {
    let mut drags = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Brain), (), _>(world, |q, w| {
        let dragged = |b: &Brain| if let Graph::Predator(g) = &b.fsm { g.bodies.dragged() } else { None };
        q.iter(w).filter_map(|(e, n, b)| Some((n.id.0, e, dragged(b)?))).collect::<Vec<_>>()
    });
    drags.sort_unstable();
    for (_, e, corpse) in drags {
        let Some(c) = entity(world, corpse).filter(|&c| !is_dead(world, c)) else { continue };
        let Some(at) = bounds::position(world, e) else { continue };
        let q = bounds::rotation_of(world, e);
        let to = dragged_position(arr(at), arr(q.rotate(v3(0.0, 0.0, 1.0))), arr(q.rotate(v3(0.0, 1.0, 0.0))));
        let shape = crate::animal::corpse::body_of(world, c);
        crate::item_physics::dragged::move_position(world, c, v3(to[0], to[1], to[2]), shape);
    }
}

impl PreyEnv for Predator {
    fn take_corpse(&mut self, food: u64) -> bool {
        let mut taken = false;
        self.inline(food, |w, _| {
            if let Some(c) = entity(w, food).filter(|&c| crate::deployable::ctx::is(w, c, "BaseCorpse")) {
                taken = super::food::remove(w, c);
            }
        });
        taken
    }

    fn corpse_lasts(&mut self, corpse: u64) -> bool {
        self.world.as_ref().is_some_and(|w| entity(w, corpse).is_some_and(|c| !is_dead(w, c)))
    }

    fn set_corpse_dragged(&mut self, corpse: u64, on: bool) {
        self.inline(corpse, |w, _| {
            if let Some(c) = entity(w, corpse) {
                super::critter::set_networked_flag(w, c, RESERVED3, on);
            }
        });
    }

    fn find_player(&mut self) -> Option<u64> {
        let t = StateEnv::find_target(self)?;
        CombatEnv::non_npc_player(self, t).then_some(t)
    }

    fn twig_foundation_point(&mut self, player: u64) -> Option<V3> {
        let from = StateEnv::owner_position(self);
        let w = self.world.as_ref()?;
        let f = nearest_twig_foundation(w, self.me, entity(w, player)?)?;
        Some(arr(bounds::closest_point(w, f, v3(from[0], from[1], from[2]))))
    }

    fn trace_blocked(&mut self, from: V3, to: V3, mask: i32) -> bool {
        let Some(physics) = &self.physics else { return false };
        let (v, length) = (|a: V3| v3(a[0], a[1], a[2]), math::magnitude(math::sub(to, from)));
        physics.game().trace(v(from), v(math::normalized(math::sub(to, from))), 0.0, length, mask, None).is_some()
    }

    fn owner_extents_y(&mut self) -> f32 {
        let Some(w) = self.world.as_ref() else { return 0.0 };
        let prefab = w.get::<Networkable>(self.me).and_then(|n| w.resource::<crate::truth::Prefabs>().get(n.prefab_id));
        prefab.and_then(|p| p.bounds).map_or(0.0, |b| b.extents.y)
    }

    fn center_point(&mut self, id: u64) -> V3 {
        let center = self.world.as_ref().and_then(|w| Some(bounds::center_point(w, entity(w, id)?)));
        center.map_or_else(|| HuntEnv::entity_position(self, id), arr)
    }
}

impl BreakEnv for Predator {
    /// An invoke's kill lands after it, as its `OnAttacked` does.
    fn break_twig_foundation(&mut self) -> bool {
        let Some(entity) = self.twig_foundation else { return false };
        self.effects.push(Effect::KillGib { entity });
        true
    }
}
