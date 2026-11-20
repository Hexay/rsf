//! A turret's non-saved fields by vanilla name (`watch::Field`, crate::vector): the `Brain`'s, the
//! rsf-io node's `targetVisible`/`authDirty`, and the prefab constants ours reads.

use bevy_ecs::prelude::{Entity, World};

use super::{Brain, scan, with_brain};
use crate::clocks::sentry::geom;
use crate::probe::{V, inventory};
use crate::vector::{FromValue, Json};

crate::part_fields!(Brain {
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

// ours' `NPCAutoTurret.IsEntityHostile` always counts sleepers (`clocks::sentry::scan`)
inventory::submit! {
    crate::watch::Field { path: "useSleeperHostile", read: |w, e| brain(w, e).filter(|b| !b.player).map(|_| V::Bool(true)), set: None }
}
