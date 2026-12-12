//! A Gen2 brain's `SenseComponent` (a part of its host, `H::Part`) over ours' `rsf_ai` senses
//! (animal::brain::sense_component). `Target` is the brain's (no watch::Field path); the statics are
//! statics.rs paths, as field_bind.rs would bind them: a hand impl marks the whole trait bound
//! (handover § Batch 4).

use super::{EcsCx, H};
use crate::animal::brain::sense_component;
use crate::emit::traits::*;

impl EcsCx<'_> {
    fn brain_host(&self, this: H) -> bevy_ecs::prelude::Entity {
        match this {
            H::Part(e, _) => e,
            _ => rsf_emit::unbound(&format!("SenseComponent of {this:?}: not a brain part")),
        }
    }
}

fn no_brain<T>() -> T {
    rsf_emit::unbound("SenseComponent: host has no Gen2 brain")
}

impl T_Gen2_SenseComponent for EcsCx<'_> {
    T_Gen2_SenseComponent_generated!();
    fn Gen2_SenseComponent__CanTarget(&mut self, this: H, entity: H) -> bool {
        let e = self.brain_host(this);
        let t = match entity {
            H::Null => None,
            h => Some(self.e(h)),
        };
        sense_component::can_target(&mut self.world, e, t).unwrap_or_else(no_brain)
    }

    fn Gen2_SenseComponent__ClearTarget(&mut self, this: H, forget: bool) {
        let e = self.brain_host(this);
        sense_component::clear_target(&mut self.world, e, forget).unwrap_or_else(no_brain)
    }

    fn Gen2_SenseComponent__Target(&mut self, this: H) -> H {
        let e = self.brain_host(this);
        let id = sense_component::target(&mut self.world, e).unwrap_or_else(no_brain);
        H::of(id.and_then(|id| self.world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied()))
    }

    fn set_Gen2_SenseComponent__Target(&mut self, this: H, v: H) {
        let e = self.brain_host(this);
        let id = match v {
            H::Null => None,
            h => Some(self.world.get::<crate::entity::Networkable>(self.e(h)).map_or_else(|| rsf_emit::unbound("SenseComponent.Target: no net id"), |n| n.id.0)),
        };
        sense_component::set_target(&mut self.world, e, id).unwrap_or_else(no_brain)
    }

    fn Gen2_SenseComponent__lookBehindDotThreshold(&mut self) -> f32 {
        self.static_get("Rust.Ai.Gen2.SenseComponent.lookBehindDotThreshold")
    }

    fn Gen2_SenseComponent__lookDistanceThresholdSq(&mut self) -> f32 {
        self.static_get("Rust.Ai.Gen2.SenseComponent.lookDistanceThresholdSq")
    }
}
