//! What the needs queue (`clocks::needs`) asks of an animal's brain.

use bevy_ecs::prelude::*;
use rsf_ai::livestock::Need;

use super::{SHADOW, herd};

/// `IsGrazingFromTrough` of `e`; false without a brain.
pub fn grazes_from_trough(world: &World, e: Entity) -> bool {
    super::with_owner(world, e, |o| o.grazing_trough.is_some()).unwrap_or(false)
}

/// `TickPersonalSpace` on `e` at `Time.time` `at`: `needs[PersonalSpace]` from `value` after
/// `seconds`, among the herd as it stands now; as it is without a brain.
pub fn tick_personal_space(world: &World, e: Entity, value: f32, at: f32, seconds: f32) -> f32 {
    let i = Need::PersonalSpace as usize;
    let moved = SHADOW.with_borrow_mut(|s| {
        let (_, sh) = s.as_mut().filter(|(w, _)| *w == world.id())?;
        let own = sh.animals.iter().position(|a| a.ls.entity == e)?;
        let (mates, bodies) = sh.animals.iter_mut().map(|a| herd::snapshot(&mut a.ls)).unzip();
        let ls = &mut sh.animals[own].ls;
        (ls.herd, ls.bodies) = (mates, bodies);
        // `own.needs` is empty until the brain's first pass (mod.rs `lend`)
        ls.own.needs.resize(ls.own.needs.len().max(i + 1), 0.0);
        ls.own.needs[i] = value;
        let was = std::mem::replace(&mut ls.h.now, f64::from(at));
        ls.begin(world);
        let cv = ls.cv();
        let (o, mut env) = ls.owner();
        o.tick_personal_space(&mut env, &cv, seconds);
        ls.end();
        ls.h.now = was;
        Some(ls.own.needs[i])
    });
    moved.unwrap_or(value)
}
