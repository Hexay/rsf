//! The vehicle push boxes (`vehiclePhysBoxes`, `TriggerNotify`s on the moving leaves): switched on
//! at 10 % of the clip and off at 80 % (open.rs `start_checking_for_blockages`); a blocker entering
//! one reverses the door. The boxes' volumes, poses and enter events are the engine's.

use super::flags::OPEN;
use super::open::set_open;
use super::{Door, DoorEnv};
use crate::env::traced;

/// `BaseEntity.Flags.Reserved1`: the door opened the reverse way.
pub const RESERVED1: i32 = 0x80;

/// The door subclass' blockage overrides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PushKind {
    pub only_check_for_vehicles: bool,
    pub inverse_dot_check: bool,
    pub check_on_close: bool,
    pub ignore_blockage_dot_check: bool,
    pub can_reverse_open: bool,
}

impl PushKind {
    /// `SiegeTowerDoor`, `SmallRamp`, `AnimalFenceGate`, else `Door`'s.
    pub fn of(type_name: &str, can_reverse_open: bool) -> Self {
        let (only, inverse, on_close, ignore) = match type_name {
            "SiegeTowerDoor" => (false, true, false, false),
            "SmallRamp" => (false, false, false, true),
            "AnimalFenceGate" => (true, false, true, true),
            _ => (true, false, true, false),
        };
        Self { only_check_for_vehicles: only, inverse_dot_check: inverse, check_on_close: on_close, ignore_blockage_dot_check: ignore, can_reverse_open }
    }
}

/// What a `TriggerNotify`'s `entityContents` entry is, as `OnObjects` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ContentKind {
    /// `BaseMountable`: its `BlocksDoors` (false only for `Sled`).
    Mountable { blocks_doors: bool },
    /// `BaseVehicleModule`: its `Vehicle.BlocksDoors` (None: no vehicle).
    Module { vehicle_blocks_doors: Option<bool> },
    BoatBuildingBlock,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Content {
    pub kind: ContentKind,
    /// `IsValid()`, and whether it is the door or the door's parent.
    pub valid: bool,
    pub is_self_or_parent: bool,
    /// The blocker's position: the entry's, a module's `VehicleParent()`'s.
    pub blocker_pos: [f32; 3],
}

/// A push box's `transform.forward` and `position`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PushBox {
    pub forward: [f32; 3],
    pub position: [f32; 3],
}

/// port: Door.OnObjects — `active` = the trigger's `isActiveAndEnabled`; `boxes` = every push box
/// of the door (the dot check reads them all).
pub fn on_objects(env: &mut dyn DoorEnv, d: &mut Door, k: &PushKind, active: bool, contents: &[Content], boxes: &[PushBox]) {
    traced(env, "Door.OnObjects", d.id, &[], |env| {
        if !active || (!d.has(OPEN) && !k.check_on_close) {
            return;
        }
        let Some(blocker) = contents.iter().find(|c| blocks(k, c)) else { return };
        let was_open = d.has(OPEN);
        let reverse = d.has(RESERVED1);
        if d.def.check_phys_boxes_on_open && !k.can_reverse_open && !k.ignore_blockage_dot_check {
            let inside = !boxes.iter().any(|b| {
                let dot = dot(b.forward, normalized(sub(blocker.blocker_pos, b.position)));
                if k.inverse_dot_check { dot < 0.0 } else { dot > 0.0 }
            });
            if inside == was_open || inside == reverse {
                return;
            }
        }
        env.reverse_door_animation(d, was_open, reverse);
        set_open(env, d, !was_open, true);
        stop_checking_for_blockages(env, d);
        env.client_rpc_bools(d.id, "OnDoorInterrupted", &[was_open, reverse]);
    })
}

fn blocks(k: &PushKind, c: &Content) -> bool {
    if !k.only_check_for_vehicles {
        return c.valid && !c.is_self_or_parent;
    }
    match c.kind {
        ContentKind::Mountable { blocks_doors } => blocks_doors,
        ContentKind::Module { vehicle_blocks_doors } => vehicle_blocks_doors == Some(true),
        ContentKind::BoatBuildingBlock => true,
        ContentKind::Other => false,
    }
}

/// port: Door.StopCheckingForBlockages
pub fn stop_checking_for_blockages(env: &mut dyn DoorEnv, d: &Door) {
    traced(env, "Door.StopCheckingForBlockages", d.id, &[], |env| {
        if d.def.vehicle_push_boxes {
            env.toggle_vehicle_push_boxes(d, false);
            env.cancel_invoke(d.id, "DisableVehiclePhysBox");
        }
    })
}

/// port: Door.EnableVehiclePhysBoxes
pub fn enable_vehicle_phys_boxes(env: &mut dyn DoorEnv, d: &Door) {
    traced(env, "Door.EnableVehiclePhysBoxes", d.id, &[], |env| env.toggle_vehicle_push_boxes(d, true))
}

/// port: Door.DisableVehiclePhysBox
pub fn disable_vehicle_phys_box(env: &mut dyn DoorEnv, d: &Door) {
    traced(env, "Door.DisableVehiclePhysBox", d.id, &[], |env| env.toggle_vehicle_push_boxes(d, false))
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `Vector3.normalized`: zero below 1e-5 magnitude.
fn normalized(v: [f32; 3]) -> [f32; 3] {
    let m = dot(v, v).sqrt();
    if m > 1e-5 { [v[0] / m, v[1] / m, v[2] / m] } else { [0.0; 3] }
}
