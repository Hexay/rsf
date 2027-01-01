//! A submarine's collision damage: `OnCollisionEnter` → `ProcessCollision` keeps the worst hit,
//! `VehicleFixedUpdate` deals it at most every 0.33 s. Its effect: `heli_collision::collision_fx`.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physx::reports::{Actor, Report};
use rsf_unity::mathf::{inverse_lerp, lerp};

use super::{PhysxBody, Scene};
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// `maxDamageThisTick`, `nextCollisionDamageTime`.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Hits {
    max: f32,
    next: f32,
}

pub(super) fn is_sub(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("BaseSubmarine"))
}

/// port: BaseSubmarine.OnCollisionEnter — `ProcessCollision` for each report naming a
/// submarine's body, unless the other side is gone: `impulse.magnitude / fixedDeltaTime` from
/// 100000 to 2500000 maps to damage 1 to 200, the largest kept.
#[crate::probe::hit]
pub(super) fn on_reports(world: &mut World, reports: &[Report], now: f32) {
    let subs: HashMap<u32, Entity> = world
        .query::<(Entity, &PhysxBody)>()
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } => Some((id, e)),
            _ => None,
        })
        .filter(|&(_, e)| is_sub(world, e))
        .collect();
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    s.sub_hits.retain(|e, _| subs.values().any(|x| x == e));
    let mut shown = Vec::new();
    for r in reports {
        for (me, them) in [(r.a.0, r.b.0), (r.b.0, r.a.0)] {
            let (Actor::Dynamic(id), false) = (me, them == Actor::Gone) else { continue };
            let Some(&e) = subs.get(&id) else { continue };
            let value = rsf_unity::arr::magnitude(r.impulse) / crate::item_physics::FIXED_DT;
            let t = inverse_lerp(100_000.0, 2_500_000.0, value);
            if t > 0.0 {
                let h = s.sub_hits.entry(e).or_default();
                h.max = h.max.max(lerp(1.0, 200.0, t));
                shown.push((e, rsf_unity::arr::vec3(r.point)));
            }
        }
    }
    // a replay's effects are its pins'
    if !crate::populate::pinned::active(world) {
        for (e, point) in shown {
            super::heli_collision::collision_fx(world, e, point, now);
        }
    }
}

/// port: BaseSubmarine.VehicleFixedUpdate's collision damage, at fixed time `now`.
#[crate::probe::hit]
pub(super) fn deal(world: &mut World, e: Entity, now: f32) {
    let amount = {
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        let Some(h) = s.sub_hits.get_mut(&e).filter(|h| now >= h.next && h.max > 0.0) else { return };
        let amount = h.max;
        (h.next, h.max) = (now + 0.33, 0.0);
        amount
    };
    crate::combat::hurt_call::hurt_amount(world, e, amount, crate::combat::damage::COLLISION, Some(e), false);
}
