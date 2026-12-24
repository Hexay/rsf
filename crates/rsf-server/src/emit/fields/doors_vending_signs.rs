//! The `doors_vending_signs` group's hand field entries: out/emit/fields/doors_vending_signs/ (research/emit/FIELDS.md).
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use rsf_deploy::signs::{Class, Frame, Sign};
use rsf_deploy::vending::Machine;

use crate::base::door_model::DoorState;
use crate::deployable::display::vending::Vending;
use crate::deployable::signs::state;
use crate::entity::cast_noclip::AnimationStateChange;
use crate::probe::{V, inventory};
use crate::vector::{FromValue, Json};
use crate::vector::fields::UNMODELLED;

fn bool_of(v: &Json) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("not a bool: {v}"))
}

/// A net id, null as `None`.
fn id_of(v: &Json) -> Result<Option<u64>, String> {
    if v.is_null() { Ok(None) } else { v.as_u64().map(Some).ok_or_else(|| format!("not a net id: {v}")) }
}

fn opt_id(id: Option<u64>) -> V {
    id.map_or(V::Null, V::Id)
}

fn door(w: &World, e: Entity, f: fn(&DoorState) -> V) -> Option<V> {
    w.get::<DoorState>(e).map(f)
}

fn set_door(w: &mut World, e: Entity, v: &Json, put: fn(&mut DoorState, bool)) -> Result<(), String> {
    let x = bool_of(v)?;
    put(&mut *w.get_mut::<DoorState>(e).ok_or(UNMODELLED)?, x);
    Ok(())
}

/// field: AnimatedBuildingBlock.animatorIsOpen
inventory::submit! {
    crate::watch::Field {
        path: "animatorIsOpen",
        read: |w, e| door(w, e, |s| V::Bool(s.anim_open)),
        set: Some(|w, e, v| set_door(w, e, v, |s, x| s.anim_open = x)),
    }
}

/// field: AnimatedBuildingBlock.animatorNeedsInitializing
inventory::submit! {
    crate::watch::Field {
        path: "animatorNeedsInitializing",
        read: |w, e| door(w, e, |s| V::Bool(s.anim_needs_init)),
        set: Some(|w, e, v| set_door(w, e, v, |s, x| s.anim_needs_init = x)),
    }
}

/// field: Door.isSecurityDoor
inventory::submit! {
    crate::watch::Field {
        path: "isSecurityDoor",
        read: |w, e| door(w, e, |s| V::Bool(s.is_security_door)),
        set: Some(|w, e, v| set_door(w, e, v, |s, x| s.is_security_door = x)),
    }
}

// gotcha: the tap has no end of the clip: a door set animating never finishes
/// field: AnimatedBuildingBlock.isAnimating
inventory::submit! {
    crate::watch::Field {
        path: "isAnimating",
        read: |w, e| door(w, e, |s| V::Bool(s.busy_until.is_some())),
        set: Some(|w, e, v| set_door(w, e, v, |s, x| s.busy_until = x.then_some(s.busy_until.unwrap_or(f32::INFINITY)))),
    }
}

/// field: AnimatedBuildingBlock.lastAnimationStateChange
inventory::submit! {
    crate::watch::Field {
        path: "lastAnimationStateChange",
        read: |w, e| w.get::<DoorState>(e).map(|_| V::F32(w.get::<AnimationStateChange>(e).map_or(0.0, |a| a.0))),
        set: Some(|w, e, v| {
            let t = f32::from_value(v).ok_or_else(|| format!("not a float: {v}"))?;
            w.get_entity_mut(e).map_err(|_| UNMODELLED)?.insert(AnimationStateChange(t));
            Ok(())
        }),
    }
}

fn machine(w: &World, e: Entity, f: fn(&Machine) -> V) -> Option<V> {
    w.get::<Vending>(e).map(|v| f(&v.m))
}

fn set_machine(w: &mut World, e: Entity, f: impl FnOnce(&mut Machine)) -> Result<(), String> {
    f(&mut w.get_mut::<Vending>(e).ok_or(UNMODELLED)?.m);
    Ok(())
}

// gotcha: ours keeps it only as the DroneAccessible (Reserved3) flag, which vanilla sets right after
// every store; the store is a no-op and a vector's flags restore it
/// field: VendingMachine.droneAccessible
inventory::submit! {
    crate::watch::Field {
        path: "droneAccessible",
        read: |w, e| w.get::<Vending>(e).map(|_| V::Bool(crate::base::flags::has(w, e, crate::base::flags::RESERVED3))),
        set: Some(|w, e, v| {
            bool_of(v)?;
            w.get::<Vending>(e).map(|_| ()).ok_or_else(|| UNMODELLED.to_owned())
        }),
    }
}

/// field: VendingMachine.industrialItemIncoming
inventory::submit! {
    crate::watch::Field {
        path: "industrialItemIncoming",
        read: |w, e| machine(w, e, |m| V::Bool(m.industrial_incoming)),
        set: Some(|w, e, v| { let x = bool_of(v)?; set_machine(w, e, |m| m.industrial_incoming = x) }),
    }
}

/// field: VendingMachine.myMarker
inventory::submit! {
    crate::watch::Field {
        path: "myMarker",
        read: |w, e| machine(w, e, |m| opt_id(m.marker)),
        set: Some(|w, e, v| { let x = id_of(v)?; set_machine(w, e, |m| m.marker = x) }),
    }
}

/// `e`'s sign when its class is one of `classes`.
fn sign(w: &World, e: Entity, classes: &[Class]) -> Option<Sign> {
    classes.contains(&state::class(w, e)?).then(|| state::current(w, e)).flatten()
}

fn set_sign(w: &mut World, e: Entity, f: impl FnOnce(&mut Sign)) -> Result<(), String> {
    state::edit(w, e, |_, s| f(s)).then_some(()).ok_or_else(|| UNMODELLED.to_owned())
}

const EASEL: &[Class] = &[Class::Signage, Class::PhotoFrame];

/// field: Signage.__sync_EaselId
/// field: PhotoFrame.__sync_EaselId
inventory::submit! {
    crate::watch::Field {
        path: "__sync_EaselId",
        read: |w, e| sign(w, e, EASEL).map(|s| V::Id(s.easel_id)),
        set: Some(|w, e, v| { let x = id_of(v)?.unwrap_or(0); set_sign(w, e, |s| s.easel_id = x) }),
    }
}

/// field: Signage._cachedParentEasel
/// field: PhotoFrame._cachedParentEasel
inventory::submit! {
    crate::watch::Field {
        path: "_cachedParentEasel",
        read: |w, e| sign(w, e, EASEL).map(|s| opt_id(s.cached_easel)),
        set: Some(|w, e, v| { let x = id_of(v)?; set_sign(w, e, |s| s.cached_easel = x) }),
    }
}

/// field: ShutterFrame.__sync_IsShutterOpen
inventory::submit! {
    crate::watch::Field {
        path: "__sync_IsShutterOpen",
        read: |w, e| sign(w, e, &[Class::PhotoFrame]).filter(|s| matches!(s.frame, Frame::Shutter)).map(|s| V::Bool(s.shutter_open)),
        set: Some(|w, e, v| { let x = bool_of(v)?; set_sign(w, e, |s| s.shutter_open = x) }),
    }
}

/// field: OrnateFrame.__sync_FrameText
inventory::submit! {
    crate::watch::Field {
        path: "__sync_FrameText",
        read: |w, e| sign(w, e, &[Class::PhotoFrame]).filter(|s| matches!(s.frame, Frame::Ornate)).map(|s| s.frame_text.map_or(V::Null, V::Str)),
        set: Some(|w, e, v| {
            let x = match v {
                Json::Null => None,
                Json::String(t) => Some(t.clone()),
                _ => return Err(format!("can't decode {v}")),
            };
            set_sign(w, e, |s| s.frame_text = x)
        }),
    }
}

// ours ports no partition (BringUp/RebuildVisibility): it stays torn down, as vanilla's at room.occlusion 0
/// field: RoomOcclusionManager.partitionActive
inventory::submit! {
    crate::watch::Static { path: "RoomOcclusionManager.partitionActive", read: |_| V::Bool(false), set: None }
}

/// field: RoomOcclusionManager.visibilityPortalVersion
inventory::submit! {
    crate::watch::Static { path: "RoomOcclusionManager.visibilityPortalVersion", read: |_| V::Int(0), set: None }
}

/// field: Rust.Ai.Gen2.Nav.RustNavDoorGates.apertureHalfThickness
inventory::submit! {
    crate::watch::Static {
        path: "Rust.Ai.Gen2.Nav.RustNavDoorGates.apertureHalfThickness",
        read: |_| V::F32(rsf_nav::build::doors::APERTURE_HALF_THICKNESS),
        set: None,
    }
}

// only the DoorStress console commands clear it; ours has none (npc::navbuild::doorflags keeps owners)
/// field: Rust.Ai.Gen2.Nav.RustNavDoorGates.ownershipEnabled
inventory::submit! {
    crate::watch::Static { path: "Rust.Ai.Gen2.Nav.RustNavDoorGates.ownershipEnabled", read: |_| V::Bool(true), set: None }
}
