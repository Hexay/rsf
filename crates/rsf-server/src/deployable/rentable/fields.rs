//! Vector state paths of a rentable shop (`crate::watch::Field`). A `TimeSince` / `TimeUntil` is recorded as the game time it
//! counts from or to, which is what ours keeps.

use bevy_ecs::prelude::*;
use rsf_nav::dict::Dict;
use rsf_vectors::format::f32_of;

use super::{RentableShop, vars};
use crate::probe::{V, bits};
use crate::vector::Json;
use crate::watch::Field;

fn shop(w: &mut World, e: Entity) -> Result<Mut<'_, RentableShop>, String> {
    w.get_mut::<RentableShop>(e).ok_or_else(|| "not a rentable shop".to_owned())
}

fn float(v: &Json) -> Result<f32, String> {
    f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

fn times(d: &Dict<u64, f32>) -> V {
    V::Json(Json::Object(d.iter().map(|(user, t)| (user.to_string(), bits(*t).into())).collect()))
}

fn read_times(v: &Json, into: &mut Dict<u64, f32>) -> Result<(), String> {
    into.clear();
    for (user, t) in v.as_object().ok_or_else(|| format!("not a dictionary: {v}"))? {
        into.try_add(user.parse().map_err(|_| format!("not a user: {user}"))?, float(t)?);
    }
    Ok(())
}

macro_rules! time_field {
    ($path:literal, $field:ident) => {
        crate::probe::inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<RentableShop>(e).map(|s| V::F32(s.$field)),
                set: Some(|w, e, v| { shop(w, e)?.$field = float(v)?; Ok(()) }),
            }
        }
    };
}

time_field!("TimeSinceShopOpened", opened_at);
time_field!("lastRentCheck", last_rent_check);
time_field!("nextRentDue", next_rent_due);

crate::probe::inventory::submit! {
    Field {
        path: "ShopNumber",
        read: |w, e| w.get::<RentableShop>(e).map(|s| V::Int(s.number.into())),
        set: Some(|w, e, v| {
            shop(w, e)?.number = v.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| format!("not an int: {v}"))?;
            Ok(())
        }),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "breakInStarts",
        read: |w, e| w.get::<RentableShop>(e).map(|s| times(&s.break_in_starts)),
        set: Some(|w, e, v| read_times(v, &mut shop(w, e)?.break_in_starts)),
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "intruders",
        read: |w, e| w.get::<RentableShop>(e).map(|s| times(&s.intruders.lock())),
        set: Some(|w, e, v| read_times(v, &mut shop(w, e)?.intruders.lock())),
    }
}

// The sync vars are set by the save `pre` carries.
crate::probe::inventory::submit! {
    Field {
        path: "__sync_ShopOwnerId",
        read: |w, e| w.get::<RentableShop>(e).map(|_| V::Id(vars::owner(w, e))),
        set: None,
    }
}

crate::probe::inventory::submit! {
    Field {
        path: "__sync_CurrentRentMultiplier",
        read: |w, e| w.get::<RentableShop>(e).map(|_| V::F32(vars::rent_multiplier(w, e))),
        set: None,
    }
}
