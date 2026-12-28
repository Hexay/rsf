//! The slot machine's fields by vanilla name (`watch::Field`, crate::vector) and the invoker of its payout.

use bevy_ecs::prelude::{Entity, World};

use super::slot_machine::{self, SlotSpin, state, state_mut};
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, Json, Leaf, Vector};

crate::part_fields!(SlotSpin {
    "CurrentSpinPlayer" => |s| s.player;
});

macro_rules! saved_fields {
    ($($path:literal => $field:ident;)*) => {$(
        inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| state(w, e).map(|s| Leaf::to_v(&s.$field, w)),
                set: Some(|w, e, v| {
                    let x = Leaf::from_json(v, w)?;
                    state_mut(w, e).ok_or("no SlotMachine")?.$field = x;
                    Ok(())
                }),
            }
        }
    )*};
}

saved_fields! {
    "<CurrentMultiplier>k__BackingField" => multiplier;
    "SpinResult1" => new_result1;
    "SpinResult2" => new_result2;
    "SpinResult3" => new_result3;
    "SpinResultPrevious1" => old_result1;
    "SpinResultPrevious2" => old_result2;
    "SpinResultPrevious3" => old_result3;
    "SpinTime" => spin_time;
}

fn machine(w: &World, storage: Entity) -> Option<Entity> {
    crate::children::parent_of(w, storage).filter(|&m| w.get::<SlotSpin>(m).is_some())
}

// Kept on the machine, vanilla's is the storage's.
inventory::submit! {
    crate::watch::Field {
        path: "Amount",
        read: |w, e| Some(Leaf::to_v(&w.get::<SlotSpin>(machine(w, e)?)?.amount, w)),
        set: Some(|w, e, v| {
            let x = Leaf::from_json(v, w)?;
            let m = machine(w, e).ok_or("no SlotMachine above")?;
            w.get_mut::<SlotSpin>(m).ok_or("no SlotSpin")?.amount = x;
            Ok(())
        }),
    }
}

pub fn calculate_payout(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let this: Entity = FromProbe::from_probe(&mut Cx::new(world, v), "this")?;
    let win = slot_machine::calculate_payout(world, this);
    crate::vector::answers::put_out("bonus", V::Json(win.as_ref().map_or(0, |w| w.bonus).into()));
    Ok(Some(win.is_some().into()))
}
