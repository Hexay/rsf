//! `SleepingBag`'s saved fields under vanilla's names, on the bag's [`Bag`]: a vector's pre state
//! sets them, its post reads them.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::bag::Bag;
use crate::probe::{V, inventory};
use crate::watch::Field;

fn bag_mut(w: &mut World, e: Entity) -> Result<bevy_ecs::world::Mut<'_, Bag>, String> {
    w.get_mut::<Bag>(e).ok_or_else(|| "no Bag".to_owned())
}

fn flag(v: &Value) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("not a bool: {v}"))
}

inventory::submit! {
    Field {
        path: "<favourite>k__BackingField",
        read: |w, e| w.get::<Bag>(e).map(|b| V::Bool(b.favourite)),
        set: Some(|w, e, v| {
            bag_mut(w, e)?.favourite = flag(v)?;
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "<showOnCompass>k__BackingField",
        read: |w, e| w.get::<Bag>(e).map(|b| V::Bool(b.show_on_compass)),
        set: Some(|w, e, v| {
            bag_mut(w, e)?.show_on_compass = flag(v)?;
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "deployerUserID",
        read: |w, e| w.get::<Bag>(e).map(|b| V::from(b.deployer)),
        set: Some(|w, e, v| {
            bag_mut(w, e)?.deployer = v.as_u64().ok_or_else(|| format!("not a SteamID: {v}"))?;
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "niceName",
        read: |w, e| w.get::<Bag>(e).map(|b| V::Str(b.nice_name.clone())),
        set: Some(|w, e, v| {
            bag_mut(w, e)?.nice_name = v.as_str().ok_or_else(|| format!("not a string: {v}"))?.to_owned();
            Ok(())
        }),
    }
}
