//! Hand registry entries for fields two or more groups use, and every base type's (research/emit/FIELDS.md);
//! the unclaimed ones are listed in `shared_claims.rs` (generated).

use bevy_ecs::prelude::*;

use crate::probe::V;
use crate::truth::base_fields::PickupFields;

/// `pickup.enabled = false` was set at runtime.
// TODO(exact): nothing in ours sets it yet (BaseFirework.TryLightFuse, ApartmentRoom.MakeEntityStatic)
#[derive(Component, Debug, Clone, Copy)]
pub struct PickupDisabled;

fn pickup(w: &World, e: Entity) -> Option<PickupFields> {
    let n = w.get::<crate::entity::Networkable>(e)?;
    let p = w.resource::<crate::truth::Prefabs>().get(n.prefab_id)?;
    p.fields.base.pickup.clone().filter(|_| p.is("BaseCombatEntity"))
}

/// field: BaseCombatEntity.Pickup.enabled
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "pickup.enabled",
        read: |w, e| pickup(w, e).map(|p| V::Bool(p.enabled && w.get::<PickupDisabled>(e).is_none())),
        set: Some(|w, e, v| {
            let on = <bool as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            match (on, pickup(w, e).map(|p| p.enabled)) {
                (false, Some(_)) => _ = w.entity_mut(e).insert(PickupDisabled),
                (true, Some(true)) => _ = w.entity_mut(e).remove::<PickupDisabled>(),
                _ => return Err(format!("pickup.enabled {on}: the prefab's is off")),
            }
            Ok(())
        }),
    }
}

macro_rules! pickup_consts {
    ($($path:literal => |$p:ident| $val:expr;)*) => {$(
        crate::probe::inventory::submit! {
            crate::watch::Field { path: $path, read: |w, e| pickup(w, e).map(|$p| $val), set: None }
        }
    )*};
}

// field: BaseCombatEntity.Pickup.{itemCount, requireBuildingPrivilege, requireEmptyInv, requireHammer, setConditionFromHealth, subtractCondition}
pickup_consts! {
    "pickup.itemCount" => |p| V::Int(i64::from(p.item_count));
    "pickup.requireBuildingPrivilege" => |p| V::Bool(p.require_building_privilege);
    "pickup.requireEmptyInv" => |p| V::Bool(p.require_empty_inv);
    "pickup.requireHammer" => |p| V::Bool(p.require_hammer);
    "pickup.setConditionFromHealth" => |p| V::Bool(p.set_condition_from_health);
    "pickup.subtractCondition" => |p| V::F32(p.subtract_condition);
}
