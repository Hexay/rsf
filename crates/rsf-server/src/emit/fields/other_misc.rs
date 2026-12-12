//! `other` group, area misc (types no other `other_<area>` takes): hand field entries (research/emit/FIELDS.md).
//! Owner: fields-small.
#![allow(unused_doc_comments)]

/// `watch::Field`s of component `$comp`'s members, read through `V::from` and set as `$t`: the
/// `part_fields!` shape for value types without a `vector::Leaf` (u64).
#[macro_export]
macro_rules! comp_fields {
    ($comp:ty { $($path:literal: $t:ty => |$c:ident| $place:expr;)* }) => {$(
        $crate::probe::inventory::submit! {
            $crate::watch::Field {
                path: $path,
                read: |w, e| w.get::<$comp>(e).map(|$c| $crate::probe::V::from($place)),
                set: Some(|w, e, v| {
                    let x = <$t as $crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
                    let mut c = w.get_mut::<$comp>(e).ok_or($crate::vector::fields::UNMODELLED)?;
                    let $c = &mut *c;
                    $place = x;
                    Ok(())
                }),
            }
        }
    )*};
}

/// field: MLRS.<CurGravityMultiplier>k__BackingField
/// field: MLRS.<RocketAmmoCount>k__BackingField
/// field: MLRS.<RocketDamageRadius>k__BackingField
/// field: MLRS.<TrueHitPos>k__BackingField
/// field: MLRS.<UserTargetHitPos>k__BackingField
/// field: MLRS.isInitialLoad
/// field: MLRS.lastSentTargetHitPos
/// field: MLRS.lastSentTrueHitPos
/// field: MLRS.leftRightInput
/// field: MLRS.upDownInput
/// field: MLRS.rocketBaseGravity
/// field: MLRS.rocketSpeed
/// field: MLRS.trueTargetHitPos
crate::part_fields!(crate::vehicle::mlrs::Mlrs {
    "<CurGravityMultiplier>k__BackingField" => |m| m.gravity_mult;
    "<RocketAmmoCount>k__BackingField" => |m| m.ammo;
    "<RocketDamageRadius>k__BackingField" => |m| m.def.damage_radius;
    "<TrueHitPos>k__BackingField" => |m| m.true_hit;
    "<UserTargetHitPos>k__BackingField" => |m| m.user_target;
    "isInitialLoad" => |m| m.initial_load;
    "lastSentTargetHitPos" => |m| m.last_sent.0;
    "lastSentTrueHitPos" => |m| m.last_sent.1;
    "leftRightInput" => |m| m.left_right;
    "upDownInput" => |m| m.up_down;
    "rocketBaseGravity" => |m| m.def.rocket_base_gravity;
    "rocketSpeed" => |m| m.def.rocket_speed;
    "trueTargetHitPos" => |m| m.true_target;
});

/// `BaseOven`'s slot layout from its prefab (PreInitShared): read-only.
fn oven_slots(w: &bevy_ecs::prelude::World, e: bevy_ecs::prelude::Entity, f: fn(&crate::truth::base_fields::OvenFields) -> i32) -> Option<crate::probe::V> {
    crate::base::oven::fields(w, e).map(|o| crate::probe::V::Int(f(&o).into()))
}

/// field: BaseOven._inputSlotIndex
crate::probe::inventory::submit! {
    crate::watch::Field { path: "_inputSlotIndex", read: |w, e| oven_slots(w, e, |o| o.fuel_slots), set: None }
}

/// field: BaseOven._outputSlotIndex
crate::probe::inventory::submit! {
    crate::watch::Field { path: "_outputSlotIndex", read: |w, e| oven_slots(w, e, |o| o.fuel_slots + o.input_slots), set: None }
}
