//! `other` group, area misc (types no other `other_<area>` takes): hand field entries (research/emit/FIELDS.md).
//! Owner: fields-small.
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use rsf_deploy::vending::Npc;

use crate::deployable::display::vending::Vending;
use crate::probe::{V, inventory};
use crate::vector::fields::UNMODELLED;
use crate::vector::{FromValue, Json};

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

fn npc_vending(w: &World, e: Entity) -> Option<(&Vending, &Npc)> {
    let v = w.get::<Vending>(e)?;
    Some((v, v.m.npc.as_ref()?))
}

fn set_npc<T: FromValue>(w: &mut World, e: Entity, v: &Json, put: fn(&mut Npc, T)) -> Result<(), String> {
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    put(w.get_mut::<Vending>(e).ok_or(UNMODELLED)?.into_inner().m.npc.as_mut().ok_or(UNMODELLED)?, x);
    Ok(())
}

fn floats(v: &Json) -> Option<Option<Vec<f32>>> {
    if v.is_null() {
        return Some(None);
    }
    v.as_array()?.iter().map(f32::from_value).collect::<Option<Vec<_>>>().map(Some)
}

/// field: NPCVendingMachine.BypassDynamicPricing
inventory::submit! {
    crate::watch::Field {
        path: "BypassDynamicPricing",
        read: |w, e| npc_vending(w, e).map(|(_, n)| V::Bool(n.bypass_dynamic_pricing)),
        set: Some(|w, e, v| set_npc(w, e, v, |n, x: bool| n.bypass_dynamic_pricing = x)),
    }
}

/// VendingMachine.IsInDeepSeaCached: an NPC machine's ServerInit `IsInsideDeepSea`, which ours folds into
/// `bypass_dynamic_pricing`; a machine never moves, so it's that test of its position now.
fn in_deep_sea_cached(w: &World, e: Entity) -> Option<bool> {
    let v = w.get::<Vending>(e)?;
    if v.m.npc.is_none() {
        return Some(false);
    }
    let _quiet = crate::probe::muted();
    Some(crate::events::heli::targets::in_deep_sea(crate::entity::bounds::position(w, e)?))
}

/// field: VendingMachine.IsInDeepSeaCached
inventory::submit! {
    crate::watch::Field {
        path: "IsInDeepSeaCached",
        read: |w, e| in_deep_sea_cached(w, e).map(V::Bool),
        set: Some(|w, e, v| if in_deep_sea_cached(w, e).map(serde_json::Value::Bool).as_ref() == Some(v) { Ok(()) } else { Err(UNMODELLED.into()) }),
    }
}

/// field: NPCVendingMachine.preserveSalesData
inventory::submit! {
    crate::watch::Field {
        path: "preserveSalesData",
        read: |w, e| npc_vending(w, e).map(|(_, n)| V::Bool(n.preserve_sales_data)),
        set: Some(|w, e, v| set_npc(w, e, v, |n, x: bool| n.preserve_sales_data = x)),
    }
}

/// field: NPCVendingMachine.lastHourCheck
inventory::submit! {
    crate::watch::Field {
        path: "lastHourCheck.time",
        read: |w, e| npc_vending(w, e).map(|(m, _)| V::F32(m.last_hour_check)),
        set: Some(|w, e, v| {
            let x = f32::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            npc_vending(w, e).ok_or(UNMODELLED)?;
            w.get_mut::<Vending>(e).ok_or(UNMODELLED)?.last_hour_check = x;
            Ok(())
        }),
    }
}

/// field: NPCVendingMachine.refillTimes
inventory::submit! {
    crate::watch::Field {
        path: "refillTimes",
        read: |w, e| npc_vending(w, e).map(|(_, n)| n.refill_times.clone().map_or(V::Null, V::Floats)),
        set: Some(|w, e, v| {
            let x = floats(v).ok_or_else(|| format!("can't decode {v}"))?;
            w.get_mut::<Vending>(e).ok_or(UNMODELLED)?.into_inner().m.npc.as_mut().ok_or(UNMODELLED)?.refill_times = x;
            Ok(())
        }),
    }
}

// the prefab's (truth vending.json); ours has no `ChangeRefillTime`
/// field: NPCVendingMachine.RefillTime
inventory::submit! {
    crate::watch::Field {
        path: "RefillTime",
        read: |w, e| {
            npc_vending(w, e)?;
            let prefab = w.get::<crate::entity::Networkable>(e)?.prefab_id;
            crate::deployable::display::refill_time(w, prefab).map(V::F32)
        },
        set: None,
    }
}

/// `BaseOven`'s slot layout from its prefab (PreInitShared): read-only.
fn oven_slots(w: &World, e: Entity, f: fn(&crate::truth::base_fields::OvenFields) -> i32) -> Option<V> {
    crate::base::oven::fields(w, e).map(|o| V::Int(f(&o).into()))
}

/// field: BaseOven._inputSlotIndex
inventory::submit! {
    crate::watch::Field { path: "_inputSlotIndex", read: |w, e| oven_slots(w, e, |o| o.fuel_slots), set: None }
}

/// field: BaseOven._outputSlotIndex
inventory::submit! {
    crate::watch::Field { path: "_outputSlotIndex", read: |w, e| oven_slots(w, e, |o| o.fuel_slots + o.input_slots), set: None }
}
