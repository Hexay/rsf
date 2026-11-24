//! A cross-entity call made inline inside a predator's FSM tick, at vanilla's call point: the world
//! (moved into the host for the tick, predator_tick.rs `tick`) made whole around it. Each step's
//! order against vanilla: research/ai/gen2fsm.md § Item (c).

use bevy_ecs::prelude::*;

use super::predator::Predator;
use super::predator_tick::known_of;
use super::{Ai, Excl};
use crate::entity::Transform;
use crate::entity::rpc::rpc_to_group;
use crate::rand::lend::{Lent, give_back_detached, lend_detached};
use crate::truth::StringPool;
use crate::world::layers::TerrainLayers;

impl Predator {
    /// Runs `f` on the whole world now, then refreshes what the tick knows of `target`; false
    /// (`f` not run) outside a tick.
    pub(super) fn inline(&mut self, target: u64, f: impl FnOnce(&mut World, Entity)) -> bool {
        let (Some(mut world), Some(mut ai)) = (self.world.take(), self.ai.take()) else { return false };
        let e = self.me;
        for (name, args) in std::mem::take(&mut self.host.sends) {
            let id = world.resource::<StringPool>().get(name);
            rpc_to_group(&mut world, e, id, args);
        }
        for (flag, on) in std::mem::take(&mut self.host.flags) {
            super::critter::set_networked_flag(&mut world, e, flag, on);
        }
        let pose = (self.host.parts.agent.as_ref().map_or(self.host.pose.0, |a| a.position), Predator::owner_rotation(self));
        let before = swap_transform(&mut world, e, super::place::transform_of(pose));
        ai.nav = self.host.nav.take().map(Excl::new);
        world.insert_resource(ai);
        if let Some(l) = self.host.layers.take() {
            world.insert_resource(l);
        }
        give_back_detached(&mut world, std::mem::replace(&mut self.host.rand, Lent(World::new())));
        f(&mut world, e);
        self.host.rand = lend_detached(&mut world);
        self.host.layers = world.remove_resource::<TerrainLayers>();
        let mut ai = world.remove_resource::<Ai>().unwrap_or_default();
        if let Some(k) = known_of(&world, &ai, e, target, self.host.now) {
            match self.known.iter_mut().find(|o| o.facts.id == target) {
                Some(o) => *o = k,
                None => self.known.push(k),
            }
        }
        self.host.nav = ai.nav.take().map(Excl::into_inner);
        if let Some(b) = before {
            swap_transform(&mut world, e, b);
        }
        (self.world, self.ai) = (Some(world), Some(ai));
        true
    }
}

/// `e`'s Transform set to `to` without change detection (vanilla's state wrote `Owner.transform`;
/// `place` still lands and sends the pose after the tick); the one it had.
fn swap_transform(world: &mut World, e: Entity, to: (crate::math::Vec3, crate::math::Vec3)) -> Option<(crate::math::Vec3, crate::math::Vec3)> {
    let mut tf = world.get_mut::<Transform>(e)?;
    let tf = tf.bypass_change_detection();
    let was = (tf.position, tf.rotation);
    (tf.position, tf.rotation) = to;
    Some(was)
}
