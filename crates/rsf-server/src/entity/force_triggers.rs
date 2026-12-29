//! `BaseEntity.ForceUpdateTriggers` over ours' trigger kinds (parenting, vehicle hurt, player detection) and its
//! next-step exit-only pass.

use bevy_ecs::prelude::*;

use super::invoke::Invoke;

pub const ACTION: &str = "BaseEntity.ForceUpdateTriggersAction";

/// `ForceUpdateTriggers(enter, exit, invoke)`: `invoke` queues [`action`] at
/// `Time.time - Time.fixedTime + Time.fixedDeltaTime * 1.5` (after the next fixed step).
pub fn force_update_triggers(world: &mut World, e: Entity, enter: bool, exit: bool, invoke: bool) {
    let push_first = crate::vehicle::push_trigger::leaves_first(world, e);
    if push_first {
        crate::vehicle::push_trigger::force_update(world, e, false, exit);
    }
    crate::parent::trigger::force_update(world, e, enter, exit);
    crate::vehicle::hurt::force_update(world, e, enter, exit);
    crate::vehicle::push_trigger::force_update(world, e, enter, exit && !push_first);
    crate::io::detector::force_update(world, e, enter, exit);
    if invoke {
        // Gotcha: a packet runs before ours' fixed steps, after vanilla's: not `clocks::fixed::fixed_time`
        let time = crate::determinism::start::time(world);
        let fixed = crate::persist::clocks::fixed_time(world, time);
        let delay = (f64::from(time) - f64::from(fixed) + crate::clocks::fixed::FIXED_DT * 1.5) as f32;
        super::invoke_lockstep::invoke(world, e, Invoke::ForceUpdateTriggers, delay);
    }
}

/// port: BaseEntity.ForceUpdateTriggersAction — the exit-only pass, unless destroyed.
#[crate::probe::hit]
pub fn action(world: &mut World, e: Entity) {
    if world.get_entity(e).is_ok() {
        force_update_triggers(world, e, false, true, false);
    }
}
