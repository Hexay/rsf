//! What a boat's vectors record that no restore takes from a save: the time the boat was made.

use serde_json::Value;

use super::FromValue;
use crate::vehicle::Vehicle;

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "boatSpawnTime",
        read: |w, e| {
            let boat = w.get::<Vehicle>(e).filter(|_| crate::deployable::ctx::is(w, e, "PlayerBoat"))?;
            Some(boat.boat_spawn_time.unwrap_or(0.0).into())
        },
        set: Some(|w, e, j: &Value| {
            let t = <f32 as FromValue>::from_value(j).ok_or_else(|| format!("can't decode {j}"))?;
            w.get_mut::<Vehicle>(e).ok_or("no Vehicle")?.boat_spawn_time = Some(t);
            Ok(())
        }),
    }
}
