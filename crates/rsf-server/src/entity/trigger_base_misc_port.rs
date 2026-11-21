//! `TriggerBase`'s registry and exclude-layer mask (TriggerBase.cs:30-100, 170-180) and
//! `TriggerPlayerForce.OnDisable`. Breadth pass: unwired.

use bevy_ecs::prelude::*;

use super::trigger_port::{BeingDisabled, TriggerBase, on_disable};

/// `TriggerBase._allTriggerBase` (a HashSet; ours insertion-ordered) and `UseExcludeLayers`.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct AllTriggers {
    pub list: Vec<Entity>,
    pub use_exclude_layers: bool,
}

/// port: TriggerBase.UpdateExcludeLayers — each trigger collider's `excludeLayers =
/// ~interestLayers`, only with `UseExcludeLayers`; `None` = left alone.
#[crate::probe::hit]
pub fn update_exclude_layers(world: &World, t: Entity) -> Option<i32> {
    if !world.get_resource::<AllTriggers>().is_some_and(|a| a.use_exclude_layers) {
        return None;
    }
    world.get::<TriggerBase>(t).map(|b| !b.interest_layers)
}

/// port: TriggerBase.Awake — registered, then its exclude mask.
#[crate::probe::hit]
pub fn awake(world: &mut World, t: Entity) -> Option<i32> {
    let mut a = world.get_resource_or_insert_with(AllTriggers::default);
    if !a.list.contains(&t) {
        a.list.push(t);
    }
    update_exclude_layers(world, t)
}

/// port: TriggerBase.OnDestroy
#[crate::probe::hit]
pub fn on_destroy(world: &mut World, t: Entity) {
    if let Some(mut a) = world.get_resource_mut::<AllTriggers>() {
        a.list.retain(|&x| x != t);
    }
}

/// port: TriggerBase.set_IsBeingDisabled
#[crate::probe::hit]
pub fn set_is_being_disabled(world: &mut World, t: Entity, v: bool) {
    if v {
        world.entity_mut(t).insert(BeingDisabled);
    } else {
        world.entity_mut(t).remove::<BeingDisabled>();
    }
}

/// `TriggerPlayerForce`'s `HackDisableTick` invoke, while armed.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerForceTick(pub Option<f32>);

/// port: TriggerPlayerForce.OnDisable — cancel `HackDisableTick`, then `TriggerBase.OnDisable`.
#[crate::probe::hit]
pub fn player_force_on_disable(world: &mut World, t: Entity) {
    if let Some(mut k) = world.get_mut::<PlayerForceTick>(t) {
        k.0 = None;
    }
    on_disable(world, t);
}
