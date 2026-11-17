//! `Networkable.secondaryGroup` (a ComputerStation viewer's camera group): its near ring joins the
//! player's high-priority and full subscription sets (DefaultSubscriberStrategy.AddSecondaryGroup).

use bevy_ecs::prelude::*;

use super::visibility::VisibilityGrid;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecondaryGroup(pub u32);

/// port: Networkable.SwitchSecondaryGroup — a change re-runs `OnSubscriptionChange`.
#[crate::probe::hit]
pub fn switch_secondary_group(world: &mut World, player: Entity, group: Option<u32>) {
    if world.get::<SecondaryGroup>(player).map(|g| g.0) == group {
        return;
    }
    match group {
        Some(g) => world.entity_mut(player).insert(SecondaryGroup(g)),
        None => world.entity_mut(player).remove::<SecondaryGroup>(),
    };
    super::groups::on_subscription_change(world, player);
}

/// `wanted` (the primary group's ring) plus the secondary group's near ring, not yet in it.
pub fn add_secondary(world: &World, e: Entity, mut wanted: Vec<u32>) -> Vec<u32> {
    if let Some(&SecondaryGroup(g)) = world.get::<SecondaryGroup>(e) {
        for n in world.resource::<VisibilityGrid>().visible_from_near(g) {
            if !wanted.contains(&n) {
                wanted.push(n);
            }
        }
    }
    wanted
}
