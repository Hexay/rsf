//! The vector harness's view of `NetworkPositionTick` (crate::vector): its invoker and the
//! non-saved fields it reads and writes, by vanilla name. A player's runs from `MovePosition`
//! (`super::position_tick`), a physics body's is `item_physics::net_position`'s; any other sender's is lockstep's handler invoke
//! (`super::position_net`), whose state the fields then read.

use std::cell::RefCell;
use std::collections::HashSet;

use bevy_ecs::prelude::{Entity, World};

use super::invoke_handler::{InvokeHandler, invoke_randomized, is_invoking};
use super::network::{GROUP_UPDATE_DELAY, PendingGroupUpdate, try_schedule_group_update};
use super::player::Player;
use super::position_net::{UPDATE_NETWORK_GROUP, install_ticks_since_stopped, ticks_since_stopped};
use super::position_tick::{TicksSinceStopped, runs};
use crate::item_physics::net_position::PositionTick;
use crate::probe::{V, inventory};
use crate::sim::SimTime;
use crate::vector::{Cx, FromProbe, Json, Vector};

/// `this`'s tick with vanilla's pre `transform.hasChanged`; a run's `TransformChanged` reschedules
/// the group invoke (its send is a message, not state).
pub fn network_position_tick(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let changed = v.this().and_then(|n| n.v.get("transform.hasChanged")).and_then(Json::as_bool).ok_or("transform.hasChanged not recorded")?;
    if let Some(mut t) = world.get_mut::<PositionTick>(e) {
        t.changed = changed;
        crate::item_physics::net_position::tick_now(world, e);
    } else if !is_player(world, e) {
        // off lockstep the bench has no handler: `vector::scope` drops the one put here
        world.get_resource_or_insert_with(InvokeHandler::default);
        super::position_net::tick(world, e, changed);
        CHANGED.with_borrow_mut(|c| c.remove(&e));
    } else if runs(world, e, changed) {
        let now = world.resource::<SimTime>().seconds();
        try_schedule_group_update(&mut world.entity_mut(e), now);
    }
    Ok(None)
}

/// `TryScheduleUpdateNetworkGroup` on `this`; ours' callers (position tickers) skip the
/// `ShouldUpdateNetworkGroup` check, true for every ticker.
pub fn try_schedule_update_network_group(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    if super::state_port::should_update_network_group(world, e) {
        let now = world.resource::<SimTime>().seconds();
        try_schedule_group_update(&mut world.entity_mut(e), now);
    }
    Ok(None)
}

/// `ticksSinceStopped`: a physics body's tick, the handler's for another non-player sender, else
/// the player's component.
pub(crate) fn ticks(w: &World, e: Entity) -> u8 {
    let n = if let Some(t) = w.get::<PositionTick>(e) {
        Some(t.stopped)
    } else if on_handler(w, e) {
        ticks_since_stopped(w, e)
    } else {
        w.get::<TicksSinceStopped>(e).map(|t| t.0)
    };
    n.unwrap_or(0)
}

/// Sets [`ticks`]' source.
pub(crate) fn set_ticks(w: &mut World, e: Entity, n: u8) {
    if let Some(mut t) = w.get_mut::<PositionTick>(e) {
        t.stopped = n;
    } else if on_handler(w, e) {
        install_ticks_since_stopped(w, e, n);
    } else {
        w.entity_mut(e).insert(TicksSinceStopped(n));
    }
}

fn is_player(w: &World, e: Entity) -> bool {
    w.get::<Player>(e).is_some()
}

fn is_physics(w: &World, e: Entity) -> bool {
    w.get::<PositionTick>(e).is_some()
}

/// A sender whose tick state is the handler's (`super::position_net`).
fn on_handler(w: &World, e: Entity) -> bool {
    networked(w, e) && !is_player(w, e) && !is_physics(w, e)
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
        read: |w, e| networked(w, e).then(|| V::Int(ticks(w, e).into())),
        set: Some(|w, e, v| {
            let n = v.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or_else(|| format!("not a count: {v}"))?;
            set_ticks(w, e, n);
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

thread_local! {
    /// The vector's handler senders whose recorded `transform.hasChanged` no tick has consumed.
    static CHANGED: RefCell<HashSet<Entity>> = RefCell::default();
}

/// A new vector: no flags recorded yet.
pub(crate) fn forget_changed() {
    CHANGED.with_borrow_mut(HashSet::clear);
}

// gotcha: a player holds no flag; MovePosition passes its position compare and the call consumes it
inventory::submit! {
    crate::watch::Field {
        path: "transform.hasChanged",
        read: |w, e| {
            networked(w, e).then(|| V::Bool(w.get::<PositionTick>(e).map_or_else(|| CHANGED.with_borrow(|c| c.contains(&e)), |t| t.changed)))
        },
        set: Some(|w, e, v| {
            let changed = flag(v)?;
            if let Some(mut t) = w.get_mut::<PositionTick>(e) {
                t.changed = changed;
            } else if changed && on_handler(w, e) {
                CHANGED.with_borrow_mut(|c| c.insert(e));
            }
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "isCallingUpdateNetworkGroup",
        read: |w, e| networked(w, e).then(|| V::Bool(super::network::is_calling_update_network_group(w, e))),
        set: Some(|w, e, v| {
            let calling = flag(v)?;
            if on_handler(w, e) {
                // vanilla sets the flag only beside its Invoke; clearing it leaves a queued invoke queued
                if calling {
                    if !is_invoking(w, e, UPDATE_NETWORK_GROUP) {
                        w.get_resource_or_insert_with(InvokeHandler::default);
                        invoke_randomized(w, e, UPDATE_NETWORK_GROUP, GROUP_UPDATE_DELAY, -1.0, 0.0);
                    }
                    super::network::set_calling_invoked(w, e);
                } else {
                    super::network::group_update_ran(w, e);
                }
                return Ok(());
            }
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
