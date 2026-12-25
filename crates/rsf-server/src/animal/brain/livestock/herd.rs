//! The herd as each animal's FSM reads the others: a per-pass snapshot, re-taken for an animal
//! right after its tick (vanilla's animals tick in turn and see the earlier ones moved).

use bevy_ecs::prelude::World;
use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::livestock::footprint::{RestBody, RestEnv};
use rsf_ai::livestock::herd::Mate;
use rsf_ai::livestock_fsm as lf;
use rsf_ai::math::{self, V3};

use super::env_owner::{OwnEnv, combat_dead, entity_of};
use super::host::Ls;

/// What `LivestockFootprint` reads of an animal and its `RestingAgent`.
#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub id: u64,
    pub rest: RestBody,
    /// None = no agent; Some(None) = `!hasPath`; else (`destinationWS`, `currentStoppingDistance`).
    pub agent: Option<Option<(V3, f32)>>,
    /// `RestingDistance(0)`: `RestingDistance(s)` = `max(turn, s)`.
    pub turn: f32,
}

pub fn snapshot(world: &World, ls: &mut Ls) -> (Mate, Body) {
    let position = AnimalEnv::position(&mut ls.h);
    let q = ls.h.parts.agent.as_ref().map_or(ls.h.pose.1, |a| a.rotation);
    let agent = ls.h.parts.agent.as_ref().map(|a| a.following.then(|| (a.destination(), a.stopping())));
    let turn = ls.h.parts.agent.as_ref().map_or(0.0, |a| a.resting(0.0));
    let rest = RestBody { position, forward: math::rotate(q, [0.0, 0.0, 1.0]), bounds_center: ls.bounds.0, bounds_extents: ls.bounds.1 };
    let mate = Mate {
        id: ls.id,
        position,
        destroyed: entity_of(world, ls.id).is_none(),
        dead: combat_dead(world, ls.id),
        species: ls.own.species,
        prefab_id: ls.prefab_id,
        age: ls.own.age,
        is_male: ls.own.is_male,
        mother: ls.own.herd.mother,
        leading: ls.is_leading(),
        wants_to_be_alone: lf::wants_to_be_alone(ls.cur, &ls.handles),
        adult_equivalent: ls.own.params.adult_equivalent,
    };
    (mate, Body { id: ls.id, rest, agent, turn })
}

impl OwnEnv<'_> {
    fn body(&self, id: u64) -> Option<&Body> {
        self.bodies.iter().find(|b| b.id == id)
    }
}

impl RestEnv for OwnEnv<'_> {
    fn rest_body(&mut self, id: u64) -> RestBody {
        self.body(id).map_or(RestBody { position: [0.0; 3], forward: [0.0, 0.0, 1.0], bounds_center: [0.0; 3], bounds_extents: [0.0; 3] }, |b| b.rest)
    }
    fn rest_agent(&mut self, id: u64) -> Option<Option<(V3, f32)>> {
        self.body(id).and_then(|b| b.agent)
    }
    fn resting_distance(&mut self, id: u64, stopping_distance: f32) -> f32 {
        self.body(id).map_or(stopping_distance, |b| b.turn.max(stopping_distance))
    }
}
