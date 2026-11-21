//! A SAM's non-saved fields by vanilla name (`watch::Field`, crate::vector).

use bevy_ecs::prelude::{Entity, World};

use super::{Sam, TargetType, TargetTypes};
use crate::probe::{V, inventory};
use crate::vector::{FromValue, Json};

crate::part_fields!(Sam {
    "currentTarget" => |s| s.current_target;
    "staticRespawn" => |s| s.static_respawn;
    "currentAimDir" => |s| s.current_aim_dir;
    "lockOnTime" => |s| s.lock_on_time;
    "lastTargetVisibleTime" => |s| s.last_target_visible;
    "lastAmmoCount" => |s| s.last_ammo_count;
    "currentTubeIndex" => |s| s.current_tube;
    "firedCount" => |s| s.fired_count;
    "reloadVolleyFinishTime" => |s| s.reload_volley_finish;
    "sinceLastRocketFired" => |s| s.last_rocket;
});

crate::part_consts!(Sam {
    "Flag_TargetMode" => |w| rsf_io::device::sam::TARGET_MODE;
});

fn most_recent(w: &World, e: Entity, get: fn(&TargetType) -> V) -> Option<V> {
    Some(w.get::<Sam>(e)?.most_recent.as_ref().map_or(V::Null, get))
}

/// One member of `mostRecentTargetType`; null clears it (the four arrive together).
fn set_most_recent<T: FromValue>(w: &mut World, e: Entity, v: &Json, put: fn(&mut TargetType, T)) -> Result<(), String> {
    let unknown = w.get_resource::<TargetTypes>().map(|t| t.unknown).ok_or("no TargetTypes")?;
    let mut s = w.get_mut::<Sam>(e).ok_or("no Sam")?;
    if v.is_null() {
        s.most_recent = None;
        return Ok(());
    }
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    put(s.most_recent.get_or_insert(unknown), x);
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "mostRecentTargetType.scanRadius",
        read: |w, e| most_recent(w, e, |t| V::F32(t.scan_radius)),
        set: Some(|w, e, v| set_most_recent(w, e, v, |t, x: f32| t.scan_radius = x)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "mostRecentTargetType.speedMultiplier",
        read: |w, e| most_recent(w, e, |t| V::F32(t.speed_multiplier)),
        set: Some(|w, e, v| set_most_recent(w, e, v, |t, x: f32| t.speed_multiplier = x)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "mostRecentTargetType.timeBetweenBursts",
        read: |w, e| most_recent(w, e, |t| V::F32(t.time_between_bursts)),
        set: Some(|w, e, v| set_most_recent(w, e, v, |t, x: f32| t.time_between_bursts = x)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "mostRecentTargetType.applyAimError",
        read: |w, e| most_recent(w, e, |t| V::Bool(t.apply_aim_error)),
        set: Some(|w, e, v| set_most_recent(w, e, v, |t, x: bool| t.apply_aim_error = x)),
    }
}
