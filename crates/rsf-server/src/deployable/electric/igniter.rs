//! Igniter's host side (`rsf_io::igniter`): `IgniteInRange` and the node's `can_ignite`. Lights
//! ovens, siege explosives, candles and confetti cannons; not ported: the other IIgniteables
//! (torches, fireworks, sky lanterns, dud explosives).

use bevy_ecs::prelude::*;

use crate::base::flags::ON;
use crate::deployable::ctx;
use crate::io::IoState;

/// `Vis.Entities` mask of `IgniteInRange`.
const MASK: i32 = 1_237_019_409;
const ELECTRIC_SHOCK: usize = 20;

fn field(world: &World, e: Entity, name: &str, default: f32) -> f32 {
    ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(name)?.as_f64()).map_or(default, |v| v as f32)
}

/// port: Igniter.CanIgnite — `healthFraction >= 0.1`.
#[crate::probe::hit]
fn can_ignite(world: &World, e: Entity) -> bool {
    let max = crate::combat::health_port::max_health(world, e);
    let hp = world.get::<crate::combat::hurt::Combat>(e).map_or(max, |c| c.health);
    max > 0.0 && hp / max >= 0.1
}

/// port: Igniter.IgniteInRange — what is unlit and visible from the eyes lights; then the
/// igniter hurts itself and, once too damaged, re-runs its circuit.
#[crate::probe::hit]
pub fn ignite_in_range(world: &mut World, e: Entity, id: u64) {
    let range = field(world, e, "IgniteRange", 5.0);
    let Some(local) = ctx::field_point(world, e, "LineOfSightEyes") else { return };
    let eyes = crate::math::unity::transform::transform_point(&crate::vehicle::ballista::pose::entity_chain(world, e), local);
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return };
    let found = crate::building::vis::entities(world, phys, eyes, range, MASK);
    for t in found {
        if ctx::has(world, t, ON) || !crate::entity::guards::is_visible_from(world, t, eyes, f32::INFINITY) {
            continue;
        }
        if world.get::<crate::base::oven::Oven>(t).is_some() {
            crate::base::oven::start_cooking(world, t);
        } else if crate::vehicle::siege_explosive::is(world, t) {
            if !ctx::has(world, t, crate::base::flags::RESERVED1) {
                crate::vehicle::siege_explosive::ignite(world, t);
            }
        } else if ctx::is(world, t, "Candle") {
            ctx::set(world, t, ON, true);
            super::candle::update_invokes(world, t);
        } else if ctx::is(world, t, super::torch_holder::CLASS) {
            if super::torch_holder::can_ignite(world, t) {
                super::torch_holder::try_toggle(world, t, true);
            }
        } else if ctx::is(world, t, "ConfettiCannon") {
            crate::deployable::display::confetti::ignite(world, t);
        }
    }
    let damage = field(world, e, "SelfDamagePerIgnite", 0.5);
    crate::combat::hurt_call::hurt_amount(world, e, damage, ELECTRIC_SHOCK, Some(e), false);
    sync(world, e, id, true);
}

/// The node's `can_ignite` from the entity's health (`set_can_ignite`).
fn sync(world: &mut World, e: Entity, id: u64, after_ignite: bool) {
    if world.get_entity(e).is_err() {
        return;
    }
    let can = can_ignite(world, e);
    let known = world.get_resource::<IoState>().and_then(|s| match &s.io.nodes.get(&id)?.kind {
        rsf_io::kind::Kind::Igniter(x) => Some(x.can_ignite),
        _ => None,
    });
    if known.is_some_and(|k| k != can) || (after_ignite && !can) {
        crate::io::with_io(world, |io| rsf_io::igniter::set_can_ignite(io, id, can, after_ignite));
    }
}

/// Per frame before the IO queues: damage or a repair since the last frame (`OnRepair`).
pub fn poll(world: &mut World) {
    let ids: Vec<(u64, Entity)> = match world.get_resource::<IoState>() {
        Some(s) => s.io.nodes.of(|k| matches!(k, rsf_io::kind::Kind::Igniter(_))).filter_map(|n| Some((n.id, *s.ents.get(&n.id)?))).collect(),
        None => return,
    };
    for (id, e) in ids {
        sync(world, e, id, false);
    }
}
