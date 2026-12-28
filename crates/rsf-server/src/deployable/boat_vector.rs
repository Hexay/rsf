//! The steering wheel's and its privilege's unsaved fields for the vector bench (docs/net/PROBES.md § Vectors), and its
//! ServerInit run as a whole.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PlayerNameID;

use super::{boat_lock, boat_station, boat_station_wheel, ctx, steering_wheel};
use crate::building::block::Placed;
use crate::entity::NetId;
use crate::entity::networkable_port::find;
use crate::entity::saved::Restored;
use crate::privilege::vehicle_privilege::of_wheel;
use crate::probe::V;
use crate::vector::{Cx, FromProbe, FromValue, Json, Vector};
use crate::watch::Field;

/// [`steering_wheel::server_init`] with the child `CreatePrivilege` makes in it.
pub fn server_init_vector(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    steering_wheel::server_init(world, e);
    crate::children::spawn::spawn_in_server_init(world, e);
    Ok(None)
}

fn wheel_state<T>(w: &World, e: Entity, f: impl FnOnce(&Placed) -> T) -> Option<T> {
    steering_wheel::is_wheel(w, e).then(|| w.get::<Placed>(e).map(f)).flatten()
}

fn placed(w: &mut World, e: Entity) -> Result<Mut<'_, Placed>, String> {
    w.get_mut::<Placed>(e).ok_or_else(|| "no Placed".to_owned())
}

fn read_list(w: &World, e: Entity) -> Option<V> {
    if !ctx::is(w, e, "VehiclePrivilege") {
        return None;
    }
    let users = w.get::<Restored>(e)?.0.building_privilege.as_deref().map(|p| p.users.iter().map(|u| u.userid).collect::<Vec<_>>());
    Some(V::Json(users.unwrap_or_default().into()))
}

fn set_list(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let ids: Vec<u64> = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    if !ctx::is(w, e, "VehiclePrivilege") {
        return if ids.is_empty() { Ok(()) } else { Err("a list ours keeps elsewhere".to_owned()) };
    }
    let mut r = w.get_mut::<Restored>(e).ok_or("no record")?;
    let users = &mut r.0.building_privilege.get_or_insert_with(Default::default).users;
    if !users.iter().map(|u| u.userid).eq(ids.iter().copied()) {
        *users = ids.into_iter().map(|userid| PlayerNameID { userid, ..Default::default() }).collect();
    }
    Ok(())
}

fn set_code(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let code = v.as_str().ok_or_else(|| format!("not a string: {v}"))?.to_owned();
    let mut r = w.get_mut::<Restored>(e).ok_or("no record")?;
    r.0.steering_wheel.get_or_insert_with(Default::default).lock_code = Some(code);
    Ok(())
}

fn read_cached_wheel(w: &World, e: Entity) -> Option<V> {
    let cached = boat_station::is_station(w, e).then(|| w.get::<Placed>(e))??.boat.cached_wheel;
    Some(cached.map_or(V::Null, |c| V::ent(w, c)))
}

fn set_cached_wheel(w: &mut World, e: Entity, v: &Json) -> Result<(), String> {
    let wheel = match v.as_u64() {
        None => None,
        Some(id) => Some(find(w, NetId(id)).ok_or_else(|| format!("no wheel {id}"))?),
    };
    boat_station_wheel::set_cached_wheel(w, e, wheel);
    Ok(())
}

crate::probe::inventory::submit! { Field { path: "authorizedPlayers", read: read_list, set: Some(set_list) } }
crate::probe::inventory::submit! { Field { path: "cachedSteeringWheel", read: read_cached_wheel, set: Some(set_cached_wheel) } }
crate::probe::inventory::submit! {
    Field {
        path: "Privilege",
        read: |w, e| steering_wheel::is_wheel(w, e).then(|| of_wheel(w, e).map_or(V::Null, |p| V::ent(w, p))),
        set: None,
    }
}
crate::probe::inventory::submit! {
    Field {
        path: "BoatLock.Code",
        read: |w, e| steering_wheel::is_wheel(w, e).then(|| V::Str(boat_lock::code(w, e).to_owned())),
        set: Some(set_code),
    }
}
crate::probe::inventory::submit! {
    Field {
        path: "BoatLock.wrongCodes",
        read: |w, e| wheel_state(w, e, |p| V::Int(p.boat.wrong_codes.into())),
        set: Some(|w, e, v| {
            placed(w, e)?.boat.wrong_codes = i32::from_value(v).ok_or_else(|| format!("not an int: {v}"))?;
            Ok(())
        }),
    }
}
crate::probe::inventory::submit! {
    Field {
        path: "BoatLock.lastWrongTime",
        read: |w, e| wheel_state(w, e, |p| V::F32(p.boat.last_wrong_time.unwrap_or(f32::NEG_INFINITY))),
        set: Some(|w, e, v| {
            let at = f32::from_value(v).ok_or_else(|| format!("not a float: {v}"))?;
            placed(w, e)?.boat.last_wrong_time = Some(at).filter(|t| *t > f32::NEG_INFINITY);
            Ok(())
        }),
    }
}
