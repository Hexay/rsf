//! BaseModularVehicle's lift state by vanilla name (`watch::Field`, crate::vector).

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
