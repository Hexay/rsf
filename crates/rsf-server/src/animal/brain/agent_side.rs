//! A brain's agent with its engine side for one call: water, ground and `Reserved1`
//! (`RustNavMeshAgent.IsSwimming`) for the swimmers (crocodile, frog), dry for every other.

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::agent::env::WaterInfo;
use rsf_ai::agent::tick::Frame;
use rsf_ai::math::{self, V3};
use rsf_nav::NavMesh;

use super::host::Host;
use super::predator_ground::GroundEnv;
use crate::base::flags::{self, RESERVED1};
use crate::world::WorldInfo;
use crate::world::height::HeightMap;
use crate::world::layers::TerrainLayers;

/// What a swimmer's agent reads and sets of the world.
pub(super) struct Wet<'a> {
    layers: Option<&'a TerrainLayers>,
    height: &'a HeightMap,
    swimming: &'a mut bool,
    flags: &'a mut Vec<(i32, bool)>,
}

impl Wet<'_> {
    /// `WaterLevel.GetWaterInfo(p, waves: false, volumes: false)`.
    /// TODO(exact): WaterSystem.Collision's ignore volumes: under a building's water blocker it still swims.
    pub(super) fn info(&self, p: V3) -> WaterInfo {
        let terrain_height = self.height.height(p[0], p[2]);
        let Some(l) = self.layers else { return WaterInfo { terrain_height, ..WaterInfo::default() } };
        let surface_level = l.water_level(p[0], p[2]);
        WaterInfo { current_depth: crate::math::mathf::max(0.0, surface_level - p[1]), surface_level, terrain_height }
    }

    pub(super) fn swimming(&self) -> bool {
        *self.swimming
    }

    /// A flag scope sends only a changed flag.
    pub(super) fn set_swimming(&mut self, on: bool) {
        if *self.swimming != on {
            *self.swimming = on;
            self.flags.push((RESERVED1, on));
        }
    }
}

/// A swimmer's `OnEnable` sync, on `e` of the world (`a`: its agent, just bound).
pub(super) fn settle(world: &mut World, e: Entity, a: &mut Agent) {
    if a.p.can_swim {
        in_water(world, e, |env| a.settle(env));
    }
}

/// `a`'s tick in the agent pass (agents.rs), on `e` of the world.
pub(super) fn tick(world: &mut World, e: Entity, a: &mut Agent, nav: &NavMesh, fr: Frame) {
    if !a.p.can_swim {
        a.tick(nav, fr);
        return;
    }
    in_water(world, e, |env| {
        env.forward = math::rotate(a.rotation, [0.0, 0.0, 1.0]);
        a.tick_swimmer(nav, fr, env);
    });
}

/// `f` with the water swimmer `e` is in; its flag changes land after.
fn in_water(world: &mut World, e: Entity, f: impl FnOnce(&mut GroundEnv<'_>)) {
    let mut swimming = flags::has(world, e, RESERVED1);
    let mut changed = Vec::new();
    let mut env = GroundEnv::dry(None, crate::determinism::start::delta(world));
    let height = &world.resource::<WorldInfo>().height;
    env.wet = Some(Wet { layers: world.get_resource::<TerrainLayers>(), height, swimming: &mut swimming, flags: &mut changed });
    f(&mut env);
    for (flag, on) in changed {
        super::critter::set_networked_flag(world, e, flag, on);
    }
}

impl Host {
    /// The world sync a swimmer's FSM calls left owing: vanilla's wrote the transform at once.
    pub(super) fn agent_settle(&mut self) {
        if let Some((a, _, mut env)) = self.agent_side().filter(|(a, ..)| a.p.can_swim) {
            a.settle(&mut env);
        }
    }

    /// The agent, its navmesh and its engine side.
    pub(super) fn agent_side(&mut self) -> Option<(&mut Agent, &NavMesh, GroundEnv<'_>)> {
        let a = self.parts.agent.as_mut()?;
        let mut env = GroundEnv::dry(None, self.dt);
        env.forward = math::rotate(a.rotation, [0.0, 0.0, 1.0]);
        if a.p.can_swim {
            env.wet = Some(Wet { layers: self.layers.as_ref(), height: &self.height, swimming: &mut self.swimming, flags: &mut self.flags });
        }
        Some((a, self.nav.as_ref()?, env))
    }

    /// `RustNavMeshAgent.Tick` of a host kept between frames (the livestock's).
    pub(super) fn agent_tick(&mut self) {
        let fr = Frame { dt: self.dt, smooth_dt: self.smooth_dt, time: self.now as f32 };
        let Some((a, nav, mut env)) = self.agent_side() else { return };
        match a.p.can_swim {
            true => a.tick_swimmer(nav, fr, &mut env),
            false => a.tick(nav, fr),
        };
    }

    /// `Agent.Unpause` once no source holds it.
    pub(super) fn agent_unpause(&mut self) {
        let Some((a, nav, mut env)) = self.agent_side() else { return };
        match a.p.can_swim {
            true => a.unpause_swimmer(nav, &mut env),
            false => a.unpause(nav),
        }
    }
}
