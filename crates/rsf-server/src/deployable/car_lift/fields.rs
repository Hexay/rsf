//! A car lift's fields by vanilla name (`watch::Field`, crate::vector).

use bevy_ecs::prelude::*;
use rsf_io::garage::{LiftState, OccupantLock};
use rsf_physics::Vec3;
use serde_json::Value;

use super::{CarLift, platform};
use crate::probe::{V, inventory};
use crate::vector::net_entity;
use crate::watch::Field;

/// The clip's rest pose and each frame of a deterministic run (1/32 s).
const FRAMES: i32 = 32;

fn edit(w: &mut World, e: Entity, f: impl FnOnce(&mut CarLift)) -> Result<(), String> {
    let mut l = w.get_mut::<CarLift>(e).ok_or("no car lift")?;
    f(&mut l);
    Ok(())
}

fn floats(v: Vec3) -> V {
    V::Floats(vec![v.x, v.y, v.z])
}

fn json(v: V) -> Value {
    v.json()
}

/// The clip time at which the platform is where the vector has it, to the bit.
fn pose_at(w: &mut World, e: Entity, want: &Value, read: fn(&World, Entity) -> Option<V>) -> Result<(), String> {
    if read(w, e).map(json).as_ref() == Some(want) {
        return Ok(());
    }
    let length = platform::def(w, e).ok_or("no carlift.json")?.length;
    for k in -1..=FRAMES {
        let sampled = (k >= 0).then(|| length * k as f32 / FRAMES as f32);
        edit(w, e, |l| l.anim.sampled = sampled)?;
        if read(w, e).map(json).as_ref() == Some(want) {
            return Ok(());
        }
    }
    Err("no frame of the clip has the platform there".into())
}

macro_rules! flag {
    ($path:literal, $field:ident) => {
        inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<CarLift>(e).map(|l| V::Bool(l.garage.$field)),
                set: Some(|w, e, v| {
                    let on = v.as_bool().ok_or("not a bool")?;
                    edit(w, e, |l| l.garage.$field = on)
                }),
            }
        }
    };
}

flag!("<PlatformIsOccupied>k__BackingField", platform_is_occupied);
flag!("<HasEditableOccupant>k__BackingField", has_editable_occupant);
flag!("<HasDriveableOccupant>k__BackingField", has_driveable_occupant);

inventory::submit! {
    Field {
        path: "<OccupantLockState>k__BackingField",
        read: |w, e| w.get::<CarLift>(e).map(|l| V::Int(l.garage.occupant_lock_state as i64)),
        set: Some(|w, e, v| {
            let s = match v.as_i64() {
                Some(0) => OccupantLock::CannotHaveLock,
                Some(1) => OccupantLock::NoLock,
                Some(2) => OccupantLock::HasLock,
                _ => return Err("not an OccupantLock".into()),
            };
            edit(w, e, |l| l.garage.occupant_lock_state = s)
        }),
    }
}

inventory::submit! {
    Field {
        path: "vehicleLiftState",
        read: |w, e| w.get::<CarLift>(e).map(|l| V::Int(l.garage.vehicle_lift_state as i64)),
        set: Some(|w, e, v| {
            let up = v.as_i64().ok_or("not a VehicleLiftState")? != 0;
            edit(w, e, |l| l.garage.vehicle_lift_state = if up { LiftState::Up } else { LiftState::Down })
        }),
    }
}

inventory::submit! {
    Field {
        path: "lockedOccupant",
        read: |w, e| w.get::<CarLift>(e).map(|l| l.garage.locked_occupant.map_or(V::Null, V::Id)),
        set: Some(|w, e, v| {
            let car = net_entity(w, v)?;
            let id = car.and_then(|c| w.get::<crate::entity::Networkable>(c)).map(|n| n.id.0);
            // the lift's vectors don't record its trigger; a held car sits in it, GrabOccupant took it from there
            edit(w, e, |l| (l.garage.locked_occupant, l.trigger_car, l.in_zone) = (id, car, car.into_iter().collect()))
        }),
    }
}

inventory::submit! {
    Field {
        path: "occupantTrigger.<carOccupant>k__BackingField",
        read: |w, e| {
            let id = |c| w.get::<crate::entity::Networkable>(c).map(|n| V::Id(n.id.0));
            w.get::<CarLift>(e).map(|l| l.trigger_car.and_then(id).unwrap_or(V::Null))
        },
        set: Some(|w, e, v| {
            let car = net_entity(w, v)?;
            edit(w, e, |l| (l.trigger_car, l.in_zone) = (car, car.into_iter().collect()))
        }),
    }
}

inventory::submit! {
    Field {
        path: "lootingPlayers",
        read: |w, e| {
            let id = |&p: &Entity| w.get::<crate::entity::Networkable>(p).map(|n| n.id.0);
            w.get::<CarLift>(e).map(|l| V::Json(l.looting.iter().filter_map(id).collect()))
        },
        set: Some(|w, e, v| {
            let ids = v.as_array().ok_or("not a list")?;
            let players = ids.iter().map(|id| net_entity(w, id)).collect::<Result<Vec<_>, _>>()?;
            edit(w, e, |l| l.looting = players.into_iter().flatten().collect())
        }),
    }
}

inventory::submit! {
    Field {
        path: "vehicleLiftAnim.isPlaying",
        read: |w, e| w.get::<CarLift>(e).map(|l| V::Bool(l.anim.playing)),
        set: Some(|w, e, v| {
            let on = v.as_bool().ok_or("not a bool")?;
            edit(w, e, |l| l.anim.playing = on)
        }),
    }
}

inventory::submit! {
    Field {
        path: "magnetSnap.prevSnapLocation",
        read: |w, e| w.get::<CarLift>(e).map(|l| floats(l.prev_snap)),
        set: Some(|w, e, v| {
            let p = <Vec3 as crate::vector::FromValue>::from_value(v).ok_or("not a Vector3")?;
            edit(w, e, |l| l.prev_snap = p)
        }),
    }
}

fn lift_position(w: &World, e: Entity) -> Option<V> {
    platform::lift_position(w, e).map(floats)
}

inventory::submit! {
    Field { path: "vehicleLift.position", read: lift_position, set: Some(|w, e, v| pose_at(w, e, v, lift_position)) }
}

fn snap_position(w: &World, e: Entity) -> Option<V> {
    platform::snap_pose(w, e).map(|(p, _)| floats(p))
}

inventory::submit! {
    Field { path: "vehicleLiftPos.position", read: snap_position, set: Some(|w, e, v| pose_at(w, e, v, snap_position)) }
}

fn snap_rotation(w: &World, e: Entity) -> Option<V> {
    platform::snap_pose(w, e).map(|(_, q)| V::Floats(vec![q.x, q.y, q.z, q.w]))
}

inventory::submit! {
    Field { path: "vehicleLiftPos.rotation", read: snap_rotation, set: Some(|w, e, v| pose_at(w, e, v, snap_rotation)) }
}
