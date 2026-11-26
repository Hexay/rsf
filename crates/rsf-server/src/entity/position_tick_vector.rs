//! The vector harness's view of a player's `NetworkPositionTick` (`super::position_tick`, crate::vector):
//! its invoker and the non-saved fields it reads and writes, by vanilla name.

use bevy_ecs::prelude::{Entity, World};

use super::network::{GROUP_UPDATE_DELAY, PendingGroupUpdate, try_schedule_group_update};
use super::player::Player;
use super::position_tick::{TicksSinceStopped, runs};
use crate::probe::{V, inventory};
use crate::sim::SimTime;
use crate::vector::{Cx, FromProbe, Json, Vector};

/// `runs` on `this` with vanilla's pre `transform.hasChanged`; a run's `TransformChanged` reschedules
/// the group invoke (its send is a message, not state).
pub fn network_position_tick(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    if !is_player(world, e) {
        return Err("not a player: physics bodies tick in item_physics::net_position, other types not ported".into());
    }
    let changed = v.this().and_then(|n| n.v.get("transform.hasChanged")).and_then(Json::as_bool).ok_or("transform.hasChanged not recorded")?;
    if runs(world, e, changed) {
        let now = world.resource::<SimTime>().seconds();
        try_schedule_group_update(&mut world.entity_mut(e), now);
    }
    Ok(None)
}

fn is_player(w: &World, e: Entity) -> bool {
    w.get::<Player>(e).is_some()
}

/// Any entity: BaseNetworkable's / BaseEntity's own fields.
fn networked(w: &World, e: Entity) -> bool {
    w.get::<super::Networkable>(e).is_some()
}

fn flag(v: &Json) -> Result<bool, String> {
    v.as_bool().ok_or_else(|| format!("not a bool: {v}"))
}

inventory::submit! {
    crate::watch::Field {
        path: "ticksSinceStopped",
        read: |w, e| networked(w, e).then(|| V::Int(w.get::<TicksSinceStopped>(e).map_or(0, |t| t.0).into())),
        set: Some(|w, e, v| {
            let n = v.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or_else(|| format!("not a count: {v}"))?;
            w.entity_mut(e).insert(TicksSinceStopped(n));
            Ok(())
        }),
    }
}

/// Classes whose prefabs can set `HasBrain` (BaseNPC2.InitShared; a BaseAIBrain's InitializeAI, the
/// brains' hosts: BaseNpc animals/fish, NPCPlayer pets/scientists/scarecrows, the CH47 AI).
const BRAIN_HOSTS: [&str; 4] = ["BaseNpc", "NPCPlayer", "CH47HelicopterAIController", "BaseNPC2"];

inventory::submit! {
    crate::watch::Field {
        path: "HasBrain",
        read: |w, e| {
            let brainless = prefab_field(w, e, |p| Some(!BRAIN_HOSTS.iter().any(|h| p.is(h)))).unwrap_or(false);
            (is_player(w, e) || brainless).then_some(V::Bool(false))
        },
        set: None,
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "globalBroadcast",
        read: |w, e| networked(w, e).then(|| V::Bool(w.get::<super::groups::GlobalBroadcast>(e).is_some())),
        set: None,
    }
}

/// A prefab-constant BaseNetworkable field of `e`'s prefab (components.json).
fn prefab_field<T>(w: &World, e: Entity, f: impl Fn(&crate::truth::prefabs::PrefabInfo) -> Option<T>) -> Option<T> {
    let id = w.get::<super::Networkable>(e)?.prefab_id;
    f(w.get_resource::<crate::truth::prefabs::Prefabs>()?.get(id)?)
}

inventory::submit! {
    crate::watch::Field {
        path: "globalNetworkBehavior",
        read: |w, e| prefab_field(w, e, |p| p.global_network_behavior).map(|b| V::Int(b.into())).or_else(|| is_player(w, e).then_some(V::Int(0))),
        set: None,
    }
}

inventory::submit! {
    crate::watch::Field { path: "globalBuildingBlock", read: |w, e| prefab_field(w, e, |p| p.global_building_block).map(V::Bool), set: None }
}

// ValidBounds' tutorial-island size: ours has no tutorial islands, so vanilla's constant
inventory::submit! {
    crate::watch::Static { path: "TutorialIsland.TutorialBoundsSize", read: |_| V::F32(400.0), set: None }
}

// gotcha: ours holds no flag; MovePosition passes its position compare and the call consumes it
inventory::submit! {
    crate::watch::Field {
        path: "transform.hasChanged",
        read: |w, e| networked(w, e).then_some(V::Bool(false)),
        set: Some(|_, _, v| flag(v).map(drop)),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "isCallingUpdateNetworkGroup",
        read: |w, e| networked(w, e).then(|| V::Bool(w.get::<PendingGroupUpdate>(e).is_some_and(|p| p.calling))),
        set: Some(|w, e, v| {
            let calling = flag(v)?;
            let now = w.resource::<SimTime>().seconds();
            match w.get_mut::<PendingGroupUpdate>(e) {
                Some(mut p) => p.calling = calling,
                // gotcha: the probe records the invoke's name, not its time
                None if calling => {
                    w.entity_mut(e).insert(PendingGroupUpdate { at: Some(now + GROUP_UPDATE_DELAY), calling });
                }
                None => {}
            }
            Ok(())
        }),
    }
}
