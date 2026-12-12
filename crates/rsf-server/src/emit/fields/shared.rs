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

fn loading_save(w: &World) -> bool {
    w.contains_resource::<crate::stability::LoadingSave>()
}

/// `Rust.Application.isLoading`: a save's restore, or a fresh boot's population fill while its invokes are held.
// TODO(exact): a non-lockstep fresh boot's fill holds no BootQueue, so it reads as started there
fn loading(w: &World) -> bool {
    loading_save(w) || crate::determinism::boot_queue::is_open(w)
}

/// A derived static restores only to the value ours already derives.
fn derived(v: &serde_json::Value, ours: bool) -> Result<(), String> {
    match v.as_bool() {
        Some(b) if b == ours => Ok(()),
        Some(_) => Err(crate::vector::fields::UNMODELLED.into()),
        None => Err(format!("can't decode {v}")),
    }
}

/// field: Rust.Application.isLoadingSave
crate::probe::inventory::submit! {
    crate::watch::Static {
        path: "Rust.Application.isLoadingSave",
        read: |w| V::Bool(loading_save(w)),
        set: Some(|w, v| {
            match v.as_bool().ok_or_else(|| format!("can't decode {v}"))? {
                true => w.insert_resource(crate::stability::LoadingSave),
                false => _ = w.remove_resource::<crate::stability::LoadingSave>(),
            }
            Ok(())
        }),
    }
}

/// field: Rust.Application.isLoading
crate::probe::inventory::submit! {
    crate::watch::Static { path: "Rust.Application.isLoading", read: |w| V::Bool(loading(w)), set: Some(|w, v| derived(v, loading(w))) }
}

fn prefab_id(w: &World, e: Entity) -> Option<u32> {
    w.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id)
}

/// field: BaseNetworkable.isSpawned
// TODO(exact): vanilla sets it after ServerInit; ours has `Networkable` through ServerInit too
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "isSpawned",
        read: |w, e| prefab_id(w, e).map(|_| V::Bool(crate::entity::networkable_port::is_fully_spawned(w, e))),
        set: Some(|w, e, v| derived(v, crate::entity::networkable_port::is_fully_spawned(w, e))),
    }
}

fn sync_position(w: &World, e: Entity) -> Option<bool> {
    Some(w.get_resource::<crate::truth::prefab_base::PrefabBaseFields>()?.sync_position(prefab_id(w, e)?))
}

/// field: BaseEntity.syncPosition
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "syncPosition",
        read: |w, e| sync_position(w, e).map(V::Bool),
        set: Some(|w, e, v| derived(v, sync_position(w, e).ok_or(crate::vector::fields::UNMODELLED)?)),
    }
}

/// field: Rust.Application.isServerStarted
crate::probe::inventory::submit! {
    crate::watch::Static { path: "Rust.Application.isServerStarted", read: |w| V::Bool(!loading(w)), set: Some(|w, v| derived(v, !loading(w))) }
}
