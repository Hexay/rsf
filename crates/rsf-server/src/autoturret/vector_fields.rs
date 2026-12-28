//! A turret's non-saved fields by vanilla name (`watch::Field`, crate::vector): the `Brain`'s, the
//! rsf-io node's `targetVisible`/`authDirty`, and the prefab constants ours reads.
// the `/// field:` markers are the emit sheet's claim format, not rustdoc
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};

use super::{Brain, scan, with_brain};
use crate::clocks::sentry::geom;
use crate::deployable::electric::turret_rc;
use crate::probe::{V, inventory};
use crate::vector::{FromValue, Json};

/// field: AutoTurret.lastSentAimDir
/// field: AutoTurret.gunAimInitialPitchOrTotalRot
/// field: AutoTurret.gunAimInitialYawRot
/// field: AutoTurret.<ViewerCount>k__BackingField
crate::part_fields!(Brain {
    "lastSentAimDir" => |b| b.last_sent;
    "gunAimInitialPitchOrTotalRot" => |b| b.gun_init_pitch;
    "gunAimInitialYawRot" => |b| b.gun_init_yaw;
    "nextIdleAimTime" => |b| b.next_idle_aim;
    "targetAimDir" => |b| b.target_aim_dir;
    "lastTickTime" => |b| b.last_tick_time;
    "gunAimPitchOrTotalRotLS" => |b| b.gun_ls;
    "gunAimYawRotLS" => |b| b.gun_yaw_ls;
    "target" => |b| b.target;
    "nextVisCheck" => |b| b.next_vis;
    "lastTargetSeenTime" => |b| b.last_seen;
    "lastDamageEventTime" => |b| b.last_damage;
    "lastScanTime" => |b| b.last_scan;
    "<nextShotTime>k__BackingField" => |b| b.next_shot;
    "<lastShotTime>k__BackingField" => |b| b.last_shot;
    "<ViewerCount>k__BackingField" => |b| b.viewer_count;
    "numConsecutiveMisses" => |b| b.misses;
    "lastTargetAimOffset" => |b| b.last_offset;
    "AttachedWeapon" => |b| b.weapon.weapon;
    "currentAmmoGravity" => |b| b.weapon.ammo_gravity;
    "currentAmmoVelocity" => |b| b.weapon.ammo_velocity;
    "currentBurstShotsFired" => |b| b.weapon.burst_fired;
    "shouldUpdateOnOutOfAmmo" => |b| b.weapon.out_of_ammo_update;
    "totalAmmoDirty" => |b| b.weapon.total_ammo_dirty;
    "nextAmmoCheckTime" => |b| b.weapon.next_ammo_check;
});

fn brain(w: &World, e: Entity) -> Option<&Brain> {
    w.get::<Brain>(e)
}

fn set_with<T: FromValue>(w: &mut World, e: Entity, v: &Json, f: impl FnOnce(&mut World, &mut Brain, T)) -> Result<(), String> {
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    with_brain(w, e, |w, b| f(w, b, x)).ok_or_else(|| "no Brain".to_owned())
}

inventory::submit! {
    crate::watch::Field {
        path: "peekIndex",
        read: |w, e| brain(w, e).map(|b| V::Int(b.peek as i64)),
        set: Some(|w, e, v| set_with(w, e, v, |_, b, i: u32| b.peek = i as usize)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "targetVisible",
        read: |w, e| brain(w, e).map(|b| V::Bool(scan::target_visible(w, e, b))),
        set: Some(|w, e, v| set_with(w, e, v, |w, b, x: bool| scan::set_target_visible(w, e, b, x))),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "authDirty",
        read: |w, e| brain(w, e).map(|b| V::Bool(scan::auth_dirty(w, e, b))),
        set: Some(|w, e, v| set_with(w, e, v, |w, b, x: bool| scan::set_auth_dirty(w, e, b, x))),
    }
}

fn set_rc_identifier(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let id = v.as_str().ok_or_else(|| format!("rcIdentifier: not a string: {v}"))?;
    if turret_rc::identifier(w, e) == id || turret_rc::store(w, e, id) { Ok(()) } else { Err("rcIdentifier: no record".into()) }
}

inventory::submit! {
    crate::watch::Field {
        path: "rcIdentifier",
        read: |w, e| brain(w, e).map(|_| V::Str(turret_rc::identifier(w, e))),
        set: Some(set_rc_identifier),
    }
}

/// `aimCone` as ours fires: a sentry's rig, else the turret prefab's.
fn aim_cone(w: &World, e: Entity) -> Option<f32> {
    match geom::rig(w, e) {
        Some(r) => Some(r.aim_cone),
        None => crate::deployable::ctx::prefab(w, e)?.io.as_ref()?.get("aimCone")?.as_f64().map(|c| c as f32),
    }
}

inventory::submit! {
    crate::watch::Field { path: "aimCone", read: |w, e| brain(w, e).and_then(|_| aim_cone(w, e)).map(V::F32), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "sightRange", read: |w, e| brain(w, e).map(|_| V::F32(scan::sight_range(w, e))), set: None }
}

// `YawPitchMode`: Separate 0, Merged 1 (a sentry rig with a pitch offset is Separate)
inventory::submit! {
    crate::watch::Field {
        path: "rotateMode",
        read: |w, e| brain(w, e).map(|_| V::Int(i64::from(geom::rig(w, e).is_none_or(|r| r.pitch.is_none())))),
        set: None,
    }
}

/// The `TargetTrigger`'s contents (`inside`), as net ids in vanilla's set order.
fn set_inside(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let ids = v.as_array().ok_or_else(|| format!("entityContents: not a list: {v}"))?;
    let inside = ids.iter().map(|id| crate::vector::net_entity(w, id)?.ok_or_else(|| "entityContents: null".to_owned())).collect::<Result<Vec<_>, _>>()?;
    w.get_mut::<Brain>(e).ok_or("no Brain")?.inside = inside;
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "targetTrigger.entityContents",
        // TriggerBase.OnEmpty nulls the set: an empty trigger reads null, as vanilla's
        read: |w, e| brain(w, e).map(|b| if b.inside.is_empty() { V::Null } else { V::Json(Json::Array(b.inside.iter().map(|&t| V::ent(w, t).json()).collect())) }),
        set: Some(set_inside),
    }
}

/// `totalAmmo` lives on the rsf-io node; set without `UpdateTotalAmmo`'s output refresh. A turret
/// without one (a map sentry) models no ammo: it must hold vanilla's value already.
fn set_total_ammo(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let total = i32::from_value(v).ok_or_else(|| format!("totalAmmo: can't decode {v}"))?;
    let node = crate::io::node_id(w, e);
    let mut io = w.get_resource_mut::<crate::io::IoState>();
    match node.zip(io.as_mut()).and_then(|(id, io)| io.io.nodes.get_mut(&id)).map(|n| &mut n.kind) {
        Some(rsf_io::kind::Kind::AutoTurret(t)) => t.total_ammo = total,
        _ if total == 0 => {}
        _ => return Err(format!("totalAmmo: not settable (no turret node, vanilla {total})")),
    }
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "totalAmmo",
        read: |w, e| brain(w, e).map(|_| V::Int(i64::from(super::weapon::total_ammo(w, e)))),
        set: Some(set_total_ammo),
    }
}

// ours' `NPCAutoTurret.IsEntityHostile` always counts sleepers (`clocks::sentry::scan`)
inventory::submit! {
    crate::watch::Field { path: "useSleeperHostile", read: |w, e| brain(w, e).filter(|b| !b.player).map(|_| V::Bool(true)), set: None }
}
