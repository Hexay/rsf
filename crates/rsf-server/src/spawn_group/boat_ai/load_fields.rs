//! Probe Fields of a `BoatAI` entity: ours keeps its state on the boat ([`super::Brain`]) once
//! SetupAI ran; before that (a loaded BoatAI ahead of its PostServerLoad) it has vanilla's
//! defaults. Held (`set: None`) but the loop's stamp: the bench compares, the state comes from SetupAI.

use bevy_ecs::prelude::*;

use super::Brain;
use crate::probe::V;
use crate::spawn_group::boat::BoatAi;

fn is_ai(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "BoatAI")
}

fn brain(world: &World, ai: Entity) -> Option<&Brain> {
    world.get::<Brain>(world.get::<BoatAi>(ai)?.boat)
}

/// `_autoPursue`: the prefab's, cleared only by a debug move target.
fn auto_pursue(world: &World, ai: Entity) -> Option<bool> {
    if let Some(b) = brain(world, ai) {
        return Some(b.fields.auto_pursue);
    }
    let n = world.get::<crate::entity::Networkable>(ai)?;
    world.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.fields.npc.boat_ai.map(|f| f.auto_pursue)
}

fn flag(world: &World, ai: Entity, f: fn(&Brain) -> bool) -> Option<V> {
    is_ai(world, ai).then(|| V::Bool(brain(world, ai).is_some_and(f)))
}

/// A field ours has only once set up: its default before, unknown (null) after.
fn unset(world: &World, ai: Entity, default: V) -> Option<V> {
    (is_ai(world, ai) && brain(world, ai).is_none_or(|b| !b.setup)).then_some(default)
}

macro_rules! held {
    ($path:literal, $read:expr) => {
        crate::probe::inventory::submit! {
            crate::watch::Field { path: $path, read: $read, set: None }
        }
    };
}

held!("_autoPursue", |w, e| is_ai(w, e).then(|| auto_pursue(w, e).map_or(V::Null, V::Bool)));
held!("_setupRan", |w, e| flag(w, e, |b| b.setup));
held!("_hasSpawnedScientists", |w, e| flag(w, e, |b| b.spawned_scientists));
held!("_hasKilledScientists", |w, e| flag(w, e, |b| b.killed_scientists));
// `allow_sleeping` is off: ours never sleeps a boat
held!("_isSleeping", |w, e| is_ai(w, e).then_some(V::Bool(false)));
held!("_lastPos", |w, e| is_ai(w, e).then(|| V::Floats(brain(w, e).map_or([0.0; 3], |b| [b.last_pos.x, b.last_pos.y, b.last_pos.z]).to_vec())));
held!("_timeSinceSleepy", |w, e| unset(w, e, V::F32(0.0)));
held!("_timeSinceSpawned", |w, e| unset(w, e, V::F32(0.0)));
// SetupInternal sets it, one invoke after SetupAI
held!("_boat", |w, e| is_ai(w, e).then(|| w.get::<BoatAi>(e).filter(|_| brain(w, e).is_some_and(|b| b.setup)).map_or(V::Null, |a| V::ent(w, a.boat))));
// the state cache, input provider and context buffer: SetupStateCache / SetupInternal make them
held!("_bufferContext", |w, e| unset(w, e, V::Null));
held!("_provider._boatAI", |w, e| unset(w, e, V::Null));
held!("_driveByState._beenClose", |w, e| unset(w, e, V::Null));
held!("_orbitState.currentOrbitTargetPoint", |w, e| unset(w, e, V::Null));
held!("_orbitState.orbitPercent", |w, e| unset(w, e, V::Null));
held!("_waitState._timeSinceEntered", |w, e| unset(w, e, V::Null));
held!("_waitState._timeToWait", |w, e| unset(w, e, V::Null));
held!("_wanderState._isInDeepsea", |w, e| unset(w, e, V::Null));
held!("_wanderState._macroTarget", |w, e| unset(w, e, V::Null));
held!("_wanderState._nextMacroInterval", |w, e| unset(w, e, V::Null));
held!("_wanderState._targetAngle", |w, e| unset(w, e, V::Null));
held!("_wanderState._timeSinceEntered", |w, e| unset(w, e, V::Null));
held!("_wanderState._timeSinceLastAngleChange", |w, e| unset(w, e, V::Null));
held!("_wanderState._timeSinceNewTarget", |w, e| unset(w, e, V::Null));
held!("_wanderState._timeToWait", |w, e| unset(w, e, V::Null));
held!("_wanderState._wanderAngle", |w, e| unset(w, e, V::Null));
// the BoatAI's own: a boat's storage is the boat's field, the AI's stays null
held!("storageUnitInstance", |w, e| is_ai(w, e).then_some(V::Null));
// a TimeSince records as its `Time.time` stamp. A boat with no brain is unmodelled: vanilla stamps it at
// spawn, ours keeps none and reads none
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "timeSinceLastAIUpdate",
        read: |w, e| if is_ai(w, e) { Some(V::Null) } else { w.get::<Brain>(e).map(|b| V::F32(b.last_ai_update)) },
        set: Some(|w, e, v| {
            let at = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            w.get_mut::<Brain>(e).ok_or(crate::vector::fields::UNMODELLED)?.last_ai_update = at;
            Ok(())
        }),
    }
}
