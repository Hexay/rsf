//! `TriggerParent`'s active-trigger list and small overrides, `TriggerHurtNotChild`'s entry
//! times and tick invoke, and `TriggerNotify`'s forwarding. Breadth pass: unwired.

use bevy_ecs::prelude::*;

use super::trigger_port::{TriggerObject, on_empty, on_entity_enter, on_entity_leave};
use super::trigger_subclass_port::prefab_is;

/// `TriggerParent.ActiveTriggers` (insertion order, swap-back removal) and `_TickMode`.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ActiveParentTriggers {
    pub list: Vec<Entity>,
    pub tick_mode: i32,
}

impl Default for ActiveParentTriggers {
    fn default() -> Self {
        Self { list: Vec::new(), tick_mode: 1 }
    }
}

/// port: TriggerParent.get_TickMode
#[crate::probe::hit]
pub fn tick_mode(world: &World) -> i32 {
    world.get_resource::<ActiveParentTriggers>().map_or(1, |a| a.tick_mode)
}

/// port: TriggerParent.AddToActiveTriggers — once (`StableIndex == -1`).
// TODO(exact): TickMode 0's InvokeRepeating(OnTick) and mode 1's LastTriggerWorldPos slot.
#[crate::probe::hit]
pub fn add_to_active_triggers(world: &mut World, t: Entity) {
    let mut a = world.get_resource_or_insert_with(ActiveParentTriggers::default);
    if !a.list.contains(&t) {
        a.list.push(t);
    }
}

/// port: TriggerParent.RemoveFromActiveTriggers — swap-back removal (the last fills the hole).
#[crate::probe::hit]
pub fn remove_from_active_triggers(world: &mut World, t: Entity) {
    let Some(mut a) = world.get_resource_mut::<ActiveParentTriggers>() else { return };
    if let Some(i) = a.list.iter().position(|&x| x == t) {
        a.list.swap_remove(i);
    }
}

/// port: TriggerParent.OnEmpty
#[crate::probe::hit]
pub fn trigger_parent_on_empty(world: &mut World, t: Entity) {
    on_empty(world, t);
    remove_from_active_triggers(world, t);
}

/// port: TriggerParent.CanParentNPC — never a shopkeeper unless `SkipNPCChecks`.
#[crate::probe::hit]
pub fn can_parent_npc(world: &World, npc: Entity, skip_npc_checks: bool) -> bool {
    skip_npc_checks || !prefab_is(world, npc, "NPCShopKeeper")
}

/// port: TriggerParent.OnTransformParentChanged — drops `cachedEntity`; ours has no cache.
#[crate::probe::hit]
pub fn on_transform_parent_changed(_world: &mut World, _t: Entity) {}

/// `TriggerHurtNotChild.entryTimes` and its `OnTick` invoke.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct HurtNotChild {
    pub entry_times: Option<Vec<(Entity, f32)>>,
    /// `InvokeRepeating(OnTick, 0, 1 / DamageTickRate)`: the repeat, while armed.
    pub ticking: Option<f32>,
}

/// port: TriggerHurtNotChild.OnObjects
#[crate::probe::hit]
pub fn hurt_not_child_on_objects(h: &mut HurtNotChild, damage_tick_rate: f32) {
    h.ticking = Some(1.0 / damage_tick_rate);
}

/// port: TriggerHurtNotChild.OnEmpty — only cancels the tick (no `base.OnEmpty`).
#[crate::probe::hit]
pub fn hurt_not_child_on_empty(h: &mut HurtNotChild) {
    h.ticking = None;
}

/// port: TriggerHurtNotChild.OnDisable — cancel, then `TriggerBase.OnDisable`.
#[crate::probe::hit]
pub fn hurt_not_child_on_disable(world: &mut World, t: Entity) {
    if let Some(mut h) = world.get_mut::<HurtNotChild>(t) {
        h.ticking = None;
    }
    super::trigger_port::on_disable(world, t);
}

/// port: TriggerHurtNotChild.OnEntityEnter — with a `DamageDelay`, its entry time.
// TODO(exact): Dictionary.Add throws on a duplicate key; ours keeps the first.
#[crate::probe::hit]
pub fn hurt_not_child_on_entity_enter(world: &mut World, t: Entity, e: Entity, damage_delay: f32, now: f32) {
    on_entity_enter(world, t, e);
    if damage_delay > 0.0
        && let Some(mut h) = world.get_mut::<HurtNotChild>(t)
    {
        let times = h.entry_times.get_or_insert_with(Vec::new);
        if !times.iter().any(|&(x, _)| x == e) {
            times.push((e, now));
        }
    }
}

/// port: TriggerHurtNotChild.OnEntityLeave
#[crate::probe::hit]
pub fn hurt_not_child_on_entity_leave(world: &mut World, t: Entity, e: Entity) {
    if let Some(mut h) = world.get_mut::<HurtNotChild>(t)
        && let Some(times) = h.entry_times.as_mut()
    {
        times.retain(|&(x, _)| x != e);
    }
    on_entity_leave(world, t, e);
}

/// port: TriggerNotify.OnObjects — `base`, then the target's `INotifyTrigger.OnObjects`
/// (`notify`: whether a target exists).
#[crate::probe::hit]
pub fn trigger_notify_on_objects(world: &mut World, t: Entity, notify: bool) -> bool {
    super::trigger_port::on_objects(world, t);
    notify
}

/// port: TriggerNotify.OnEmpty — `base`, then the target's `INotifyTrigger.OnEmpty`.
#[crate::probe::hit]
pub fn trigger_notify_on_empty(world: &mut World, t: Entity, notify: bool) -> bool {
    on_empty(world, t);
    notify
}

/// port: TriggerNotify.PreProcess — true: the component is removed (neither side it runs on).
#[crate::probe::hit]
pub fn trigger_notify_pre_process(serverside: bool, clientside: bool, run_serverside: bool, run_clientside: bool) -> bool {
    (!clientside || !run_clientside) && (!serverside || !run_serverside)
}

/// port: TriggerHurtNotChild.OnEnable — `timeSinceAcivation = 0`; the caller re-reads the
/// source's hurt-trigger user.
#[crate::probe::hit]
pub fn hurt_not_child_on_enable(now: f32, activated_at: &mut f32) {
    *activated_at = now;
}

/// port: TriggerMonumentIOArea.InterestedInObject — players only, then `TriggerBase`'s filter.
// TODO(exact): vanilla checks `GetComponent<BasePlayer>` on the collider's own GameObject.
#[crate::probe::hit]
pub fn monument_io_area_interested(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    obj.entity.filter(|&e| world.get::<super::player::Player>(e).is_some())?;
    super::trigger_port::interested_in_object(world, t, obj)
}

/// `TriggerAchievement`'s fields.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Achievement {
    pub server_side: bool,
    pub achievement_on_enter: String,
    pub stat_to_increase: String,
    pub required_vehicle_name: String,
    pub triggered_players: Vec<u64>,
}

/// port: TriggerAchievement.OnEntityEnter — a live, awake real player once per trigger; with a
/// `requiredVehicleName`, mounted in a vehicle whose short prefab name contains it.
// TODO(exact): `stats.Add(statToIncrease, 1)` + `Save(forceSteamSave)` is not modelled.
#[crate::probe::hit]
pub fn achievement_on_entity_enter(world: &mut World, t: Entity, e: Entity, vehicle_short_name: Option<&str>) {
    on_entity_enter(world, t, e);
    let Some(uid) = world.get::<super::player::Player>(e).map(|p| p.userid) else { return };
    let live = crate::combat::health_port::is_alive(world, e) && !super::player_flags::is_sleeping(world, e) && !super::hierarchy_port::is_npc(world, e);
    let Some(a) = world.get::<Achievement>(t).cloned() else { return };
    if !live || a.triggered_players.contains(&uid) {
        return;
    }
    if !a.required_vehicle_name.is_empty() && !vehicle_short_name.is_some_and(|n| n.contains(a.required_vehicle_name.as_str())) {
        return;
    }
    if a.server_side {
        if !a.achievement_on_enter.is_empty() {
            super::player_state::give_achievement(world, e, &a.achievement_on_enter);
        }
        if let Some(mut a) = world.get_mut::<Achievement>(t) {
            a.triggered_players.push(uid);
        }
    }
}

/// port: TriggerParentEnclosed.OnEnable — caches its `BoxCollider`; no state here.
#[crate::probe::hit]
pub fn parent_enclosed_on_enable(_world: &mut World, _t: Entity) {}

/// port: TriggerPlayerMovePos.OnDisable — cancel `HackDisableTick`, then `TriggerBase.OnDisable`.
#[crate::probe::hit]
pub fn player_move_pos_on_disable(world: &mut World, t: Entity) {
    super::trigger_base_misc_port::player_force_on_disable(world, t);
}
