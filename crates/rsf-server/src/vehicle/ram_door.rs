//! `BatteringRam`'s door: opened and shut by its RPCs, then busy until `DoorBusyTick` finds it on the ground or back in its
//! frame. What they do to the hinge and the door's Rigidbody: item_physics/physx/ram_hinge.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::base::flags::{self, RESERVED14, RESERVED15, UNUSED23};
use crate::entity::invoke_fixed::{cancel_invoke_fixed_time, invoke_repeating_fixed_time};
#[cfg(feature = "physx")]
use crate::item_physics::physx::ram_hinge as hinge;
use crate::sim::SimTime;

/// The ram door's local position (`doorTransform.localPosition`, from a recording's effects).
const RAM_DOOR: [f32; 3] = [0.0, 1.23, -3.47];

/// The door's fall in a replay without physics (`rsf.physx 0`), from a recording: only the PhysX door has vanilla's.
const RAM_DOOR_FALL: f32 = 0.55;

/// When a door without a Rigidbody lies open.
#[derive(Component, Debug, Clone, Copy)]
struct SiegeTimers {
    door_open_at: f32,
}

/// `doorServerGib`, as vanilla's prefab has it.
#[cfg(feature = "physx")]
const DOOR_GIB: &str = "assets/content/vehicles/siegeweapons/batteringram/batteringram.door.servergib.prefab";

pub const BUSY_TICK: &str = "BatteringRam.DoorBusyTick";
pub const NORMAL_BREAK_FORCE: &str = "BatteringRam.MoveToNormalBreakForce";

/// The door without a physics engine: no Rigidbody, its angle stays the closed one.
#[cfg(not(feature = "physx"))]
mod hinge {
    use bevy_ecs::prelude::*;

    pub struct Swing {
        pub still: f32,
        pub grounded: bool,
        pub angle: f32,
    }
    pub fn simulated(_: &World) -> bool {
        false
    }
    pub fn open(_: &mut World, _: Entity) {}
    pub fn close(_: &mut World, _: Entity) {}
    pub fn latch(_: &mut World, _: Entity) {}
    pub fn swing(_: &mut World, _: Entity) -> Option<Swing> {
        None
    }
    pub fn move_to_normal_break_force(_: &mut World, _: Entity) -> bool {
        false
    }
}

fn effect(world: &mut World, ram: Entity, field: &str) {
    let fx = super::prefab(world, ram).and_then(|p| p.fields.vehicle.as_ref()).and_then(|v| v.effect(field).map(str::to_owned));
    if let Some(fx) = fx {
        let [x, y, z] = RAM_DOOR;
        crate::combat::effects::run_on(world, &fx, ram, 0, rsf_physics::v3(x, y, z), PVec3::ZERO, 0, 0);
    }
}

pub fn busy(world: &World, ram: Entity) -> bool {
    flags::has(world, ram, RESERVED14)
}

/// port: BatteringRam.HasDoor
#[crate::probe::hit]
fn has_door(world: &World, ram: Entity) -> bool {
    !flags::has(world, ram, RESERVED15)
}

/// port: BatteringRam.CanOpenDoor
#[crate::probe::hit]
pub fn can_open(world: &World, ram: Entity) -> bool {
    has_door(world, ram) && !busy(world, ram) && !is_open(world, ram)
}

/// port: BatteringRam.CanCloseDoor
#[crate::probe::hit]
pub fn can_close(world: &World, ram: Entity) -> bool {
    has_door(world, ram) && !busy(world, ram) && is_open(world, ram)
}

pub fn is_open(world: &World, ram: Entity) -> bool {
    flags::has(world, ram, UNUSED23)
}

/// `Reserved14` on, with `ServerFlagsChanged`'s tick.
fn start_busy(world: &mut World, ram: Entity) {
    flags::set(world, ram, RESERVED14, true);
    invoke_repeating_fixed_time(world, ram, BUSY_TICK);
}

/// `Reserved14` off, with `ServerFlagsChanged`'s cancel.
fn end_busy(world: &mut World, ram: Entity) {
    flags::set(world, ram, RESERVED14, false);
    cancel_invoke_fixed_time(world, ram, BUSY_TICK);
}

/// port: BatteringRam.OpenDoor
#[crate::probe::hit]
pub fn open(world: &mut World, ram: Entity) {
    hinge::open(world, ram);
    if !hinge::simulated(world) {
        let door_open_at = world.resource::<SimTime>().seconds() + RAM_DOOR_FALL;
        world.entity_mut(ram).insert(SiegeTimers { door_open_at });
    }
    flags::set(world, ram, UNUSED23, true);
    start_busy(world, ram);
    cancel_invoke_fixed_time(world, ram, NORMAL_BREAK_FORCE);
    invoke_repeating_fixed_time(world, ram, NORMAL_BREAK_FORCE);
    effect(world, ram, "openEffect");
}

/// The scene took `e` in: an open door's hinge as [`open`] left it.
#[cfg(feature = "physx")]
pub fn joined(world: &mut World, e: Entity) {
    if super::prefab(world, e).is_some_and(|p| p.is("BatteringRam")) && is_open(world, e) {
        hinge::open(world, e);
        cancel_invoke_fixed_time(world, e, NORMAL_BREAK_FORCE);
        invoke_repeating_fixed_time(world, e, NORMAL_BREAK_FORCE);
    }
}

/// port: BatteringRam.CloseDoor
#[crate::probe::hit]
pub fn close(world: &mut World, ram: Entity) {
    flags::set(world, ram, UNUSED23, false);
    start_busy(world, ram);
    hinge::close(world, ram);
    effect(world, ram, "closeEffect");
}

/// port: BatteringRam.DoorBusyTick — a door still for 3 s and a door wheel on the ground each run the open end's effect.
#[crate::probe::hit]
pub fn busy_tick(world: &mut World, ram: Entity) {
    let open = is_open(world, ram);
    if !hinge::simulated(world) {
        // TODO(exact): a closing door stays busy: `doorPhysicsHinge`'s angle is only in the PhysX scene, no recording has it.
        if open && world.get::<SiegeTimers>(ram).is_none_or(|t| t.door_open_at <= world.resource::<SimTime>().seconds()) {
            effect(world, ram, "openBounceEffect");
            end_busy(world, ram);
        }
        return;
    }
    let Some(s) = hinge::swing(world, ram) else { return };
    let done = if open {
        let ends = [s.still > 3.0, s.grounded];
        for _ in ends.iter().filter(|&&end| end) {
            effect(world, ram, "openBounceEffect");
        }
        ends.contains(&true)
    } else {
        let shut = (s.angle - 90.0).abs() <= 1.0;
        if shut {
            hinge::latch(world, ram);
            effect(world, ram, "closeEndEffect");
        }
        shut
    };
    if done {
        end_busy(world, ram);
    }
}

/// port: BatteringRam.MoveToNormalBreakForce
#[crate::probe::hit]
pub fn move_to_normal_break_force(world: &mut World, ram: Entity) {
    if !hinge::move_to_normal_break_force(world, ram) {
        cancel_invoke_fixed_time(world, ram, NORMAL_BREAK_FORCE);
    }
}

/// `VehicleFixedUpdate`'s look at `doorJoint`: a door torn off goes on as a gib.
/// port: BatteringRam.SpawnDoorGib
#[cfg(feature = "physx")]
#[crate::probe::hit]
pub fn check_joint(world: &mut World, ram: Entity) {
    if !has_door(world, ram) {
        return;
    }
    let Some(torn) = hinge::torn(world, ram) else { return };
    tracing::debug!(target: "rsf_server::validate", "BatteringRam: the door's joint broke");
    end_busy(world, ram);
    flags::set(world, ram, RESERVED15, true);
    cancel_invoke_fixed_time(world, ram, NORMAL_BREAK_FORCE);
    let gib = crate::events::spawn_with(world, DOOR_GIB, torn.position.into(), |w, e| {
        let stored = crate::entity::bounds::StoredRotation::new(torn.rotation);
        if let Some(mut tf) = w.get_mut::<crate::entity::Transform>(e) {
            tf.rotation = stored.euler;
        }
        w.entity_mut(e).insert(stored);
    });
    if let Some(gib) = gib {
        crate::item_physics::launch_spinning(world, gib, torn.velocity, torn.spin);
        crate::item_physics::net_position::start_synced(world, gib);
    }
}

/// port: BatteringRam.PostServerLoad — `live`: a running vanilla's save, which did it at its own boot.
/// TODO(exact): a broken door's `DisableDoor`.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, ram: Entity, live: bool) {
    if live {
        if busy(world, ram) {
            start_busy(world, ram);
        }
        return;
    }
    flags::set(world, ram, RESERVED14, false);
    if has_door(world, ram) && is_open(world, ram) {
        open(world, ram);
    }
}
