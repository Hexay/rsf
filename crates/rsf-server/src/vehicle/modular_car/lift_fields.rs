//! BaseModularVehicle's lift state and ModularCar's lock by vanilla name (`watch::Field`, crate::vector).

use bevy_ecs::prelude::{Entity, World};

use super::lock;
use crate::entity::saved::Restored;
use crate::probe::{V, inventory};
use crate::vehicle::engine::Engine;
use crate::watch::Field;

macro_rules! flag {
    ($path:literal, $field:ident) => {
        inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::ModularCar).map(|en| V::Bool(en.0.car.$field)),
                set: Some(|w, e, v| {
                    let on = v.as_bool().ok_or("not a bool")?;
                    let mut en = w.get_mut::<Engine>(e).ok_or("no car model")?;
                    en.0.car.$field = on;
                    Ok(())
                }),
            }
        }
    };
}

flag!("disablePhysics", disable_physics);
flag!("rigidBody.isKinematic", disable_physics);
flag!("inEditableLocation", in_editable_location);
flag!("immuneToDecay", immune_to_decay);
flag!("prevEditable", prev_editable);

fn is_car(w: &World, e: Entity) -> bool {
    w.get::<Engine>(e).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::ModularCar)
}

inventory::submit! {
    Field {
        path: "<CarLock>k__BackingField.<Code>k__BackingField",
        read: |w, e| is_car(w, e).then(|| V::Str(lock::code(w, e).to_owned())),
        set: Some(|w, e, v| {
            let code = v.as_str().ok_or("not a string")?.to_owned();
            lock::set_code(w, e, code);
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "<CarLock>k__BackingField.whitelistPlayers",
        read: |w, e| {
            let users = |r: &Restored| r.0.modular_car.as_ref().map_or_else(Vec::new, |m| m.whitelist_users.clone());
            w.get::<Restored>(e).filter(|_| is_car(w, e)).map(|r| V::Json(users(r).into()))
        },
        set: Some(|w, e, v| {
            let users = v.as_array().and_then(|a| a.iter().map(|u| u.as_u64()).collect::<Option<Vec<_>>>()).ok_or("not a list of ids")?;
            lock::with_networked(w, e, |m| m.whitelist_users = users).ok_or_else(|| "a car without its record".into())
        }),
    }
}
