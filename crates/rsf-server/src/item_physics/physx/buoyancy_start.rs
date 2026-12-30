//! `BuoyancyPoint.Start` (`randomOffset = Random.Range(0, 20)` per point), and the held boats whose Buoyancy runs.

use std::sync::Arc;

use bevy_ecs::prelude::*;

use super::buoyancy_defs::{Buoyancy, Def, of};
use super::{PhysxBody, Scene};
use crate::entity::Networkable;
use crate::vehicle::Vehicle;

const START: &str = "BuoyancyPoint.Start";

/// Each point's `randomOffset`, drawn in `start_order` as `e`'s prefab's recorded calls (tools/tap RandTap.cs `Owner`).
fn start(world: &mut World, e: Entity, def: &Def, mut draw: impl FnMut(&mut World) -> f32) -> Vec<f32> {
    let prefab = world.get::<Networkable>(e).map(|n| u64::from(n.prefab_id));
    crate::rand::with_scope(world, prefab, |world| {
        let mut offsets = vec![0.0; def.points.len()];
        for &k in &def.start_order {
            offsets[k] = draw(world);
        }
        offsets
    })
}

/// A loaded boat's points start in the boot's stream, before the start frame reseeds it (a replay pins the boot's draws).
pub(super) fn start_loaded(world: &mut World, e: Entity) {
    let Some(def) = of(world, e) else { return };
    let offsets = start(world, e, &def, |w| crate::rand::range(w, START, 0.0, 20.0));
    if let Some(mut v) = world.get_mut::<Vehicle>(e) {
        v.buoyancy_offsets = offsets;
    }
}

/// The held boats with a Buoyancy, in `ListComponent<Buoyancy>` order (spawn order: net id here), each started before
/// its first FixedUpdate.
pub(super) fn held(world: &mut World) -> Vec<(Entity, u32, Arc<Def>, super::boat::BoatRb)> {
    let mut q = world.query::<(Entity, &PhysxBody, &Networkable)>();
    let mut live: Vec<(u64, Entity, u32)> = q
        .iter(world)
        .filter_map(|(e, b, n)| match *b {
            PhysxBody::Live { id, .. } => Some((n.id.0, e, id)),
            _ => None,
        })
        .collect();
    live.sort_unstable();
    let mut out = Vec::new();
    for (_, e, id) in live {
        let (Some(def), Some(rb)) = (of(world, e), super::boat::held(world, e)) else { continue };
        // TODO(exact): Kayak's LowPriorityCheck (Low priority: a clamp to the surface, no forces)
        if crate::deployable::ctx::is(world, e, "Kayak") {
            continue;
        }
        let started = world.get_non_send::<Scene>().is_some_and(|s| s.buoyancy.contains_key(&e));
        if !started {
            // TODO(exact): vanilla draws these off its real Random sequence; det scenarios should too (isolated stream here)
            // TODO(exact): a point listed twice in `points` is one component: vanilla draws for it once
            let loaded = world.get::<Vehicle>(e).map(|v| v.buoyancy_offsets.clone()).filter(|o| o.len() == def.points.len());
            let random_offset = loaded.unwrap_or_else(|| {
                start(world, e, &def, |w| crate::rand::shared::isolated_or_recorded_range(w, "BuoyancyPoint", START, 0.0, 20.0))
            });
            let st = Buoyancy {
                scale: if crate::loot::freeable::untied(world, e) { crate::loot::freeable::UNTIED_BUOYANCY } else { def.scale },
                submerged: 0.0,
                time_in_water: 0.0,
                time_out_of_water: 0.0,
                random_offset,
                was_submerged: vec![false; def.points.len()],
                artificial_height: false,
                damping: (rb.drag, rb.angular_drag),
                default_damping: (rb.drag, rb.angular_drag),
            };
            let Some(mut s) = world.get_non_send_mut::<Scene>() else { continue };
            s.buoyancy.insert(e, st);
        }
        out.push((e, id, def, rb));
    }
    out
}
