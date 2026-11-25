//! The shared Gen2 components (`SenseComponent`, `RustNavMeshAgent`) on any Gen2 host: an animal
//! brain's or a scientist's (`npc::sci2`). The traced queries and the vector bench read them here.

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::senses::Senses;
use rsf_ai::vision::Sight;

use super::{Ai, Brain, with_parts};

pub(crate) struct Gen2<'a> {
    pub senses: &'a mut Senses,
    pub sight: &'a mut Sight,
    pub agent: &'a mut Option<Agent>,
}

impl Gen2<'_> {
    pub fn agent(&self) -> Option<&Agent> {
        self.agent.as_ref()
    }
}

pub const NO_HOST: &str = "no Gen2 brain on this (class not in rsf.ai data)";

/// Whether `e` hosts the Gen2 components ours models.
pub fn hosts(world: &World, e: Entity) -> bool {
    world.get::<Brain>(e).is_some() || crate::npc::sci2::is_brained(world, e)
}

/// [`with_parts`] over either host's components. `None`: no host, or no `Ai`.
pub(crate) fn with_gen2<R>(world: &mut World, e: Entity, f: impl FnOnce(&World, &Ai, Gen2) -> R) -> Option<R> {
    if world.get::<Brain>(e).is_some() {
        return with_parts(world, e, |w, ai, p| f(w, ai, Gen2 { senses: &mut p.senses, sight: &mut p.sight, agent: &mut p.agent }));
    }
    crate::npc::sci2::with_gen2(world, e, f)
}
