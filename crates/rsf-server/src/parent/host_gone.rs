//! The end of a parenting trigger with its entity: every content leaves it.

use bevy_ecs::prelude::*;

use super::{contacts, trigger};

/// `TriggerBase.OnDisable` of `host`'s parenting triggers as its killed GameObject goes, its riders already off
/// (`BasePlayer.OnParentRemoved`).
/// TODO(exact): the contents leave in net id order, vanilla's in the order they entered.
pub fn on_disable(world: &mut World, host: Entity) {
    if trigger::triggers(world, host).is_empty() {
        return;
    }
    for e in contacts::touched(world, &[]) {
        for c in contacts::inside(world, e).into_iter().filter(|c| c.host == host) {
            trigger::leave(world, e, host, c.trigger);
        }
    }
}
