//! BasePlayer's trigger overrides (fed by `vehicle::hurt_ex`'s and `world::monument_ladders`'
//! ladders) and the delayed server fall (unwired).

use bevy_ecs::prelude::*;

use super::player::Player;

/// `onLadderCount` and the monument ladders holding the player. On [`Player`], not a component of
/// its own: inserting one mid-run moves the player's archetype, which reorders queries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ladders {
    /// A byte: wraps as vanilla's does.
    pub count: u8,
    /// `world::monument_ladders` indices, ascending.
    pub monument: Vec<usize>,
}

/// Whether `onLadderCount > 0`: `CachedState.IsOnLadder`, and `FindTrigger<TriggerLadder>` while
/// every ladder enter and leave comes through here.
pub fn in_ladder(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.ladders.count > 0)
}

/// Whether `BasePlayer.triggers` holds anything besides workbenches (`craft::workbench`).
/// TODO(exact): only the parent, safe zone, ladder and player detection triggers.
pub fn in_other_trigger(world: &World, player: Entity) -> bool {
    let held = |p: &Player| p.ladders.count > 0 || !p.parent_triggers.inside.is_empty() || !p.safe_zones.inside.is_empty();
    let id = world.get::<super::Networkable>(player).map_or(0, |n| n.id.0);
    let detected = |t: &crate::io::detector::DetectorTriggers| t.0.values().any(|inside| inside.contains(&id));
    world.get::<Player>(player).is_some_and(held) || world.get_resource().is_some_and(detected)
}

fn add(world: &mut World, player: Entity, by: u8) {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.ladders.count = p.ladders.count.wrapping_add(by);
    }
}

/// port: BasePlayer.EnterTrigger — a TriggerLadder counts, then BaseEntity's.
#[crate::probe::hit]
pub fn enter_trigger(world: &mut World, player: Entity, trigger_is_ladder: bool) -> bool {
    if trigger_is_ladder {
        add(world, player, 1);
    }
    // TODO(exact): needs BaseEntity.EnterTrigger (the trigger list it returns membership of).
    true
}

/// port: BasePlayer.LeaveTrigger
#[crate::probe::hit]
pub fn leave_trigger(world: &mut World, player: Entity, trigger_is_ladder: bool) {
    if trigger_is_ladder {
        add(world, player, u8::MAX);
    }
    // TODO(exact): needs BaseEntity.LeaveTrigger.
}

/// port: BasePlayer.OnPhysicsNeighbourChanged — a sleeper or incapacitated player re-checks its fall in 0.05 s.
#[crate::probe::hit]
pub fn on_physics_neighbour_changed(world: &mut World, player: Entity) {
    if super::player_flags::is_sleeping(world, player) || super::player_flags::is_incapacitated(world, player) {
        super::invoke_lockstep::invoke(world, player, super::invoke::Invoke::DelayedServerFall, 0.05);
    }
}

/// port: BasePlayer.DelayedServerFall — a newly set flag is sent (`SetPlayerFlag`).
#[crate::probe::hit]
pub fn delayed_server_fall(world: &mut World, player: Entity) {
    let old = super::player_flags::get(world, player);
    super::server_fall::set_server_fall(world, player, true);
    if super::player_flags::get(world, player) != old {
        world.entity_mut(player).insert(super::NetworkDirty);
    }
}
