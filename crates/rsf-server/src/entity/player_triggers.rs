//! BasePlayer's trigger overrides (fed by `vehicle::hurt_ex`'s ladders) and the delayed server
//! fall (unwired).

use bevy_ecs::prelude::*;

/// `onLadderCount` (a byte: wraps as vanilla's does).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct OnLadderCount(pub u8);

/// Whether `onLadderCount > 0`: `CachedState.IsOnLadder`, and `FindTrigger<TriggerLadder>` while
/// every ladder enter and leave comes through here.
pub fn in_ladder(world: &World, player: Entity) -> bool {
    world.get::<OnLadderCount>(player).is_some_and(|c| c.0 > 0)
}

/// port: BasePlayer.EnterTrigger — a TriggerLadder counts, then BaseEntity's.
#[crate::probe::hit]
pub fn enter_trigger(world: &mut World, player: Entity, trigger_is_ladder: bool) -> bool {
    if trigger_is_ladder {
        let n = world.get::<OnLadderCount>(player).map_or(0, |c| c.0);
        world.entity_mut(player).insert(OnLadderCount(n.wrapping_add(1)));
    }
    // TODO(exact): needs BaseEntity.EnterTrigger (the trigger list it returns membership of).
    true
}

/// port: BasePlayer.LeaveTrigger
#[crate::probe::hit]
pub fn leave_trigger(world: &mut World, player: Entity, trigger_is_ladder: bool) {
    if trigger_is_ladder {
        let n = world.get::<OnLadderCount>(player).map_or(0, |c| c.0);
        world.entity_mut(player).insert(OnLadderCount(n.wrapping_sub(1)));
    }
    // TODO(exact): needs BaseEntity.LeaveTrigger.
}

/// port: BasePlayer.OnPhysicsNeighbourChanged — a sleeper or incapacitated player re-checks its fall in 0.05 s.
#[crate::probe::hit]
pub fn on_physics_neighbour_changed(world: &mut World, player: Entity) {
    if super::player_flags::is_sleeping(world, player) || super::player_flags::is_incapacitated(world, player) {
        // TODO(exact): needs BasePlayer.DelayedServerFall on Invoke(0.05).
    }
}
