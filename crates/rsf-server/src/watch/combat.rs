//! BaseCombatEntity fields by vanilla name (crate::vector), on entities with `Combat` and players.
//! A setter given the value ours already holds changes nothing (no `CombatState` insert).

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::combat::hurt::Combat;
use crate::combat::state::{CombatState, state};
use crate::probe::{V, inventory};

fn is_combat(w: &World, e: Entity) -> bool {
    w.get::<Combat>(e).is_some() || w.get::<crate::entity::player::Player>(e).is_some()
}

fn combat_state<T>(w: &World, e: Entity, f: impl Fn(&CombatState) -> T, absent: T) -> Option<T> {
    is_combat(w, e).then_some(())?;
    Some(w.get::<CombatState>(e).map_or(absent, f))
}

fn float(v: &Value) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

inventory::submit! {
    super::Field {
        path: "lastDamage",
        read: |w, e| combat_state(w, e, |s| s.last_damage, 0).map(|d| V::Int(d as i64)),
        set: Some(|w, e, v| {
            let d = v.as_u64().ok_or_else(|| format!("not an int: {v}"))? as usize;
            if combat_state(w, e, |s| s.last_damage, 0).ok_or("no Combat")? != d {
                state(w, e).last_damage = d;
            }
            Ok(())
        }),
    }
}

inventory::submit! {
    super::Field {
        path: "lastDealtDamageTime",
        read: |w, e| combat_state(w, e, |s| s.last_dealt_damage, None).map(|t| V::F32(t.unwrap_or(f32::NEG_INFINITY))),
        set: Some(|w, e, v| {
            let t = Some(float(v)?).filter(|t| *t != f32::NEG_INFINITY);
            if combat_state(w, e, |s| s.last_dealt_damage, None).ok_or("no Combat")? != t {
                state(w, e).last_dealt_damage = t;
            }
            Ok(())
        }),
    }
}

/// A net id field (`lastAttacker`, `lastDealtDamageTo`): null, or an entity the vector built.
fn entity_arg(w: &World, v: &Value) -> Result<Option<Entity>, String> {
    match v.as_u64() {
        Some(id) => crate::farming::entity_of(w, id).map(Some).ok_or_else(|| format!("{id} not built")),
        None if v.is_null() => Ok(None),
        None => Err(format!("not a net id: {v}")),
    }
}

inventory::submit! {
    super::Field {
        path: "lastAttacker",
        read: |w, e| combat_state(w, e, |s| s.last_attacker, None).map(|a| a.map_or(V::Null, |a| V::ent(w, a))),
        set: Some(|w, e, v| {
            let a = entity_arg(w, v)?;
            if combat_state(w, e, |s| s.last_attacker, None).ok_or("no Combat")? != a {
                state(w, e).last_attacker = a;
            }
            Ok(())
        }),
    }
}

inventory::submit! {
    super::Field {
        path: "lastDealtDamageTo",
        read: |w, e| combat_state(w, e, |s| s.last_dealt_damage_to, None).map(|a| a.map_or(V::Null, |a| V::ent(w, a))),
        set: Some(|w, e, v| {
            let a = entity_arg(w, v)?;
            if combat_state(w, e, |s| s.last_dealt_damage_to, None).ok_or("no Combat")? != a {
                state(w, e).last_dealt_damage_to = a;
            }
            Ok(())
        }),
    }
}

inventory::submit! {
    super::Field {
        path: "markAttackerHostile",
        read: |w, e| {
            is_combat(w, e).then_some(())?;
            crate::combat::hurt::combat_fields(w, e).map(|f| V::from(f.mark_attacker_hostile))
        },
        set: None,
    }
}
