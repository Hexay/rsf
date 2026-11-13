//! A falling event Rigidbody (a supply drop under its parachute): PhysX's free fall stepped at
//! the fixed step, `v = (v + g·dt)(1 − drag·dt)` on the centre of mass — the spawned body's
//! `centerOfMass` (truth events.json `bodies`), the transform's height `com − centerOfMass`;
//! x and z never move.
//!
//! The landing is approximate: contact when the box's bottom (4 corners and centre, rays against
//! `mask`) comes within PhysX's contact distance; it then rests level at the mean ground height
//! under it (vanilla's box tips and slides: cm off, more on rough ground).

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use super::data::BodyDef;
use crate::entity::net_cached::with_query;
use crate::entity::{Networkable, Transform};
use crate::item_physics::FIXED_DT;
use crate::item_physics::net_position::PositionTick;
use crate::physics::Physics;

/// `Physics.gravity.y`.
const GRAVITY: f32 = -9.81;
/// Two shapes' default `contactOffset` (0.01 each).
const CONTACT_DISTANCE: f32 = 0.02;

#[derive(Component, Debug, Clone, Copy)]
pub struct Fall {
    /// The centre of mass's height and vertical velocity.
    com_y: f32,
    vy: f32,
    drag: f32,
    com_offset: f32,
    box_center: PVec3,
    half: PVec3,
    /// What a landing tests against.
    mask: i32,
    on_land: fn(&mut World, Entity),
}

/// The fixed time the falls were stepped to.
#[derive(Resource, Debug, Clone, Copy)]
struct FallClock(f32);

/// `Time.time`: under lockstep vanilla's (0 at the start frame), whose fixed steps fall on its
/// 1/16 s grid.
fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

/// The body's at rest where it is; it falls from the next fixed step.
pub fn start(world: &mut World, e: Entity, def: &BodyDef, mask: i32, on_land: fn(&mut World, Entity)) {
    let Some(y) = world.get::<Transform>(e).map(|t| t.position.y) else { return };
    let [cx, cy, cz] = def.box_center;
    let [sx, sy, sz] = def.box_size;
    let com_offset = def.center_of_mass[1];
    let fall = Fall {
        com_y: y + com_offset,
        vy: 0.0,
        drag: def.drag,
        com_offset,
        box_center: v3(cx, cy, cz),
        half: v3(sx * 0.5, sy * 0.5, sz * 0.5),
        mask,
        on_land,
    };
    world.entity_mut(e).insert(fall);
    if !world.contains_resource::<FallClock>() {
        let now = time(world);
        world.insert_resource(FallClock((now / FIXED_DT).floor() * FIXED_DT));
    }
}

/// The fixed steps due by now for every falling body (FixedUpdate runs before the frame's
/// `Update`, so one spawned this frame starts at the next step).
pub fn fixed_update(world: &mut World) {
    let Some(mut done) = world.get_resource::<FallClock>().map(|c| c.0) else { return };
    let now = time(world);
    while done + FIXED_DT <= now {
        done += FIXED_DT;
        let mut falling: Vec<(u64, Entity)> =
            with_query::<(Entity, &Networkable, &Fall), (), _>(world, |q, world| q.iter(world).map(|(e, n, _)| (n.id.0, e)).collect());
        falling.sort_unstable_by_key(|f| f.0);
        for (_, e) in falling {
            step(world, e);
        }
    }
    world.resource_mut::<FallClock>().0 = done;
}

/// The box's bottom: the lowest gap to the ground under it (corners and centre) and the mean
/// ground height there.
fn ground_gap(world: &World, e: Entity, f: &Fall) -> Option<(f32, f32)> {
    let p = world.get::<Transform>(e)?.position;
    let phys = world.resource::<Physics>();
    let filter = world.get::<Networkable>(e).map_or(QueryFilter::mask(f.mask), |n| {
        QueryFilter::mask(f.mask).ignoring(crate::entity::colliders::owner(n.id))
    });
    let bottom = f.com_y - f.com_offset + f.box_center.y - f.half.y;
    // a fast body (a CH47's crate) ends a step metres into the ground: probe from above that step
    let back = (-f.vy * FIXED_DT).max(0.0);
    let grounds: Vec<f32> = [(0.0, 0.0), (-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
        .iter()
        .filter_map(|(dx, dz)| {
            let x = p.x + f.box_center.x + dx * f.half.x;
            let origin = v3(x, bottom + 2.0 + back, p.z + f.box_center.z + dz * f.half.z);
            phys.world.raycast(origin, v3(0.0, -1.0, 0.0), 3.0 + back, &filter).map(|h| origin.y - h.distance)
        })
        .collect();
    let top = grounds.iter().copied().reduce(f32::max)?;
    Some((bottom - top, grounds.iter().sum::<f32>() / grounds.len() as f32))
}

/// One PhysX step: contact (from this pose) lands it, else gravity, damping and the move.
fn step(world: &mut World, e: Entity) {
    let Some(mut f) = world.get::<Fall>(e).copied() else { return };
    if let Some((gap, ground)) = ground_gap(world, e, &f)
        && gap < CONTACT_DISTANCE
    {
        f.com_y = ground + f.half.y - f.box_center.y + f.com_offset;
        world.entity_mut(e).remove::<Fall>();
        set_y(world, e, &f);
        (f.on_land)(world, e);
        return;
    }
    f.vy = (f.vy + GRAVITY * FIXED_DT) * (1.0 - f.drag * FIXED_DT);
    f.com_y += f.vy * FIXED_DT;
    world.entity_mut(e).insert(f);
    set_y(world, e, &f);
}

fn set_y(world: &mut World, e: Entity, f: &Fall) {
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position.y = f.com_y - f.com_offset;
    }
    if let Some(mut t) = world.get_mut::<PositionTick>(e) {
        t.changed = true;
    }
    crate::entity::colliders::move_colliders(world, e);
}
