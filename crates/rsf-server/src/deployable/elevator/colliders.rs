//! Elevator colliders vanilla switches at runtime. The elevator prefab's two server-side
//! `EntityFlag_Toggle`s (prefab dump: `rsf-assets-scan --prefab
//! assets/prefabs/deployable/elevator/elevator.prefab`): `elevator_shaft_top` (pulleys, motor, the
//! top cap across the shaft) is active only on the top floor (Reserved1), and
//! `lift_shaft_section`'s MeshCollider is disabled while Busy. Every floor's (static ones' too)
//! `FloorBlockerVolume`, and a lift's `MovementCollider` (docs/physics/SEMANTICS.md § Runtime
//! collider toggles).

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::{Vec3, v3};

use super::Elevator;
use crate::base::flags::{BUSY, RESERVED1};
use crate::deployable::ctx;
use crate::entity::{Networkable, field_parts};

/// `elevator_shaft_top`'s local position: the first chain link of every part under it.
const SHAFT_TOP: Vec3 = v3(0.0, -0.1, 0.0);

/// `lift_shaft_section`'s MeshCollider: the only Deployed mesh two links below the root.
fn is_section_mesh(p: &Part) -> bool {
    p.layer == layer::DEPLOYED && p.chain.len() == 2 && matches!(p.shape, PartShape::Mesh { .. })
}

fn is_floor(world: &World, e: Entity) -> bool {
    super::is(world, e) || super::static_load::is(world, e)
}

/// port: EntityFlag_Toggle.DoUpdate for an elevator floor's colliders, `FloorBlockerVolume`'s and
/// `ElevatorLift.MovementCollider`'s state: which prefab parts are active. `None` for any other
/// entity.
#[crate::probe::hit]
pub fn keep<'a>(world: &World, e: Entity, lib: &'a ColliderLibrary) -> Option<impl Fn(usize, &Part) -> bool + use<'a>> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    if !world.contains_resource::<crate::truth::Prefabs>() {
        return None;
    }
    let lift = ctx::is(world, e, "ElevatorLift");
    if !(is_floor(world, e) || lift) {
        return None;
    }
    let toggles = super::is(world, e);
    let (top, busy) = (ctx::has(world, e, RESERVED1), ctx::has(world, e, BUSY));
    let blocker_off = world.get::<Elevator>(e).is_some_and(|m| m.blocker_off);
    let off = if lift && busy {
        field_parts::paths(world, id, "MovementCollider")?
    } else if blocker_off {
        field_parts::paths(world, id, "FloorBlockerVolume")?
    } else {
        Vec::new()
    };
    if !toggles && off.is_empty() {
        return None;
    }
    Some(move |i: usize, p: &Part| {
        if field_parts::under(lib, id, i, &off) {
            false
        } else if toggles && p.chain.first().is_some_and(|t| t.position == SHAFT_TOP) {
            top
        } else if toggles && is_section_mesh(p) {
            !busy
        } else {
            true
        }
    })
}

/// port: Elevator.OnFlagsChanged's `FloorBlockerVolume.SetActive(Reserved1)` on a Reserved1 change,
/// port: ElevatorLift.OnFlagsChanged (`ToggleMovementCollider(!Busy)`): the toggled parts are
/// rebuilt under the new flags.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    let changed = (old ^ new) & (RESERVED1 | BUSY) != 0;
    if !changed || !world.contains_resource::<crate::truth::Prefabs>() {
        return;
    }
    if is_floor(world, e) && (old ^ new) & RESERVED1 != 0
        && let Some(mut m) = world.get_mut::<Elevator>(e)
    {
        m.blocker_off = new & RESERVED1 == 0;
    }
    if is_floor(world, e) || ctx::is(world, e, "ElevatorLift") {
        crate::entity::colliders::move_colliders(world, e);
    }
}

/// port: Elevator.Load's `FloorBlockerVolume.SetActive(Floor > 0)`.
#[crate::probe::hit]
pub fn on_load(world: &mut World, e: Entity) {
    let Some(mut m) = world.get_mut::<Elevator>(e) else { return };
    let off = m.floor <= 0;
    if m.blocker_off != off {
        m.blocker_off = off;
        crate::entity::colliders::move_colliders(world, e);
    }
}
