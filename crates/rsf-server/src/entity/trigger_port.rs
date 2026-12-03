//! `TriggerBase` contents bookkeeping (TriggerBase.cs:41-43, 147-436) and the entity side,
//! `BaseEntity.triggers` (BaseEntity.cs:3856-3950). Breadth pass: unwired; the systems with
//! triggers keep their own (`vehicle::hurt`, `parent::trigger`, `io::detector`, …). The
//! subclasses' overrides are not dispatched here. TODO(exact): vanilla's `HashSet` iteration
//! order (ours: insertion order).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::bounds::closest_point;

/// A GameObject a trigger holds: its collider's id, Unity layer, and `ToBaseEntity()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerObject {
    pub id: u64,
    pub layer: i32,
    pub entity: Option<Entity>,
}

/// `TriggerBase` on a trigger entity: `interestLayers`, `contents`, `entityContents`, and its
/// collider's world AABB (`GetComponent<Collider>().bounds`).
#[derive(Component, Debug, Clone, Default)]
pub struct TriggerBase {
    pub interest_layers: i32,
    pub enabled: bool,
    pub contents: Option<Vec<TriggerObject>>,
    pub entity_contents: Option<Vec<Entity>>,
    pub bounds: Option<(PVec3, PVec3)>,
    pub position: PVec3,
}

/// `BaseEntity.triggers`: the triggers holding the entity, in enter order.
#[derive(Component, Debug, Clone, Default)]
pub struct EntityTriggers(pub Vec<Entity>);

/// `interestLayers` of the trigger `e`'s prefab references in `field` (`PrefabInfo::trigger_ref`,
/// checked at truth load); `None` when the prefab leaves it null (no trigger: skip where vanilla
/// null-checks it).
pub fn prefab_layers(world: &World, e: Entity, field: &str) -> Option<i32> {
    let id = world.get::<super::Networkable>(e)?.prefab_id;
    world.get_resource::<crate::truth::Prefabs>()?.get(id)?.trigger_ref(field).map(|r| r.interest_layers)
}

/// The trigger `e`'s prefab references in `field`, placed at `e` (`trigger_frame`): its collider's
/// world volume and `interestLayers`; `None` for a null reference. Gotcha: the first enabled
/// collider only; every referenced trigger read through here has one.
pub fn prefab_trigger(world: &World, e: Entity, field: &str) -> Option<(rsf_physics::Volume, i32)> {
    let id = world.get::<super::Networkable>(e)?.prefab_id;
    let r = world.get_resource::<crate::truth::Prefabs>()?.get(id)?.trigger_ref(field)?;
    Some((r.world_volumes(&super::trigger_frame::trigger_frame(world, e)).into_iter().next()?, r.interest_layers))
}

fn trig(world: &World, t: Entity) -> Option<&TriggerBase> {
    world.get::<TriggerBase>(t)
}

fn trig_mut(world: &mut World, t: Entity) -> Option<Mut<'_, TriggerBase>> {
    world.get_mut::<TriggerBase>(t)
}

/// port: TriggerBase.get_HasAnyContents
#[crate::probe::hit]
pub fn has_any_contents(world: &World, t: Entity) -> bool {
    trig(world, t).and_then(|b| b.contents.as_ref()).is_some_and(|c| !c.is_empty())
}

/// port: TriggerBase.get_HasAnyEntityContents
#[crate::probe::hit]
pub fn has_any_entity_contents(world: &World, t: Entity) -> bool {
    trig(world, t).and_then(|b| b.entity_contents.as_ref()).is_some_and(|c| !c.is_empty())
}

/// port: TriggerBase.InterestedInObject — the object when its layer is in `interestLayers`.
#[crate::probe::hit]
pub fn interested_in_object(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    let mask = trig(world, t)?.interest_layers;
    let bit = 1i32.wrapping_shl(obj.layer as u32);
    (mask & bit == bit).then_some(obj)
}

/// port: BaseEntity.EnterTrigger
#[crate::probe::hit]
pub fn enter_trigger(world: &mut World, e: Entity, t: Entity) -> bool {
    let mut ent = world.entity_mut(e);
    ent.insert_if_new(EntityTriggers::default());
    if let Some(mut l) = ent.get_mut::<EntityTriggers>() {
        l.0.push(t);
    }
    true
}

/// port: BaseEntity.LeaveTrigger — the first entry for `t` goes; an empty list is freed.
#[crate::probe::hit]
pub fn leave_trigger(world: &mut World, e: Entity, t: Entity) {
    let Some(mut l) = world.get_mut::<EntityTriggers>(e) else { return };
    if let Some(i) = l.0.iter().position(|&x| x == t) {
        l.0.remove(i);
    }
    if l.0.is_empty() {
        world.entity_mut(e).remove::<EntityTriggers>();
    }
}

/// port: TriggerBase.OnEntityEnter — into `entityContents`. TODO(exact): `OnEntityEnterTrigger`.
#[crate::probe::hit]
pub fn on_entity_enter(world: &mut World, t: Entity, e: Entity) {
    let Some(mut b) = trig_mut(world, t) else { return };
    let set = b.entity_contents.get_or_insert_with(Vec::new);
    if !set.contains(&e) {
        set.push(e);
    }
}

/// port: TriggerBase.OnEntityLeave — TODO(exact): `OnEntityLeaveTrigger`.
#[crate::probe::hit]
pub fn on_entity_leave(world: &mut World, t: Entity, e: Entity) {
    if let Some(mut b) = trig_mut(world, t)
        && let Some(set) = b.entity_contents.as_mut()
    {
        set.retain(|&x| x != e);
    }
}

/// port: TriggerBase.OnObjectAdded — its entity enters both sides.
#[crate::probe::hit]
pub fn on_object_added(world: &mut World, t: Entity, obj: TriggerObject) {
    if let Some(e) = obj.entity.filter(|&e| world.get_entity(e).is_ok()) {
        enter_trigger(world, e, t);
        on_entity_enter(world, t, e);
    }
}

/// port: TriggerBase.OnObjectRemoved — the entity leaves once no other held object is its.
#[crate::probe::hit]
pub fn on_object_removed(world: &mut World, t: Entity, obj: TriggerObject) {
    let Some(e) = obj.entity else { return };
    let alive = |w: &World, o: &TriggerObject| o.entity.is_some_and(|x| w.get_entity(x).is_ok());
    let contents = trig(world, t).and_then(|b| b.contents.clone()).unwrap_or_default();
    let (mut still, mut nulls) = (false, false);
    for o in &contents {
        if !alive(world, o) {
            nulls = true;
        } else if o.entity == Some(e) {
            still = true;
            break;
        }
    }
    if nulls {
        let keep: Vec<TriggerObject> = contents.iter().copied().filter(|o| alive(world, o)).collect();
        let removed = contents.len() - keep.len();
        if let Some(mut b) = trig_mut(world, t) {
            b.contents = Some(keep);
        }
        tracing::warn!("Trigger {t:?} contained {removed} null objects, cleaned up");
    }
    if !still {
        leave_trigger(world, e, t);
        on_entity_leave(world, t, e);
    }
}

/// port: TriggerBase.OnObjects — empty on TriggerBase.
#[crate::probe::hit]
pub fn on_objects(_world: &mut World, _t: Entity) {}

/// port: TriggerBase.OnEmpty — both sets dropped.
#[crate::probe::hit]
pub fn on_empty(world: &mut World, t: Entity) {
    if let Some(mut b) = trig_mut(world, t) {
        b.contents = None;
        b.entity_contents = None;
    }
}

/// port: TriggerBase.OnTriggerEnter — an interesting object not yet held; the first one in
/// runs `OnObjects`. TODO(exact): `Debugging.checktriggers` (off by default).
#[crate::probe::hit]
pub fn on_trigger_enter(world: &mut World, t: Entity, obj: TriggerObject) {
    if !trig(world, t).is_some_and(|b| b.enabled) {
        return;
    }
    let Some(obj) = interested_in_object_enter_only(world, t, obj) else { return };
    let count = {
        let Some(mut b) = trig_mut(world, t) else { return };
        let c = b.contents.get_or_insert_with(Vec::new);
        if c.contains(&obj) {
            return;
        }
        c.push(obj);
        c.len() - 1
    };
    on_object_added(world, t, obj);
    if count == 0 && trig(world, t).and_then(|b| b.contents.as_ref()).is_some_and(|c| c.len() == 1) {
        on_objects(world, t);
    }
}

/// port: TriggerBase.OnTriggerExit — an interesting object leaves. TODO(exact):
/// `SkipOnTriggerExit` / `InterestedInObjectExitOnly` overrides.
#[crate::probe::hit]
pub fn on_trigger_exit(world: &mut World, t: Entity, obj: TriggerObject) {
    if skip_on_trigger_exit(world, t, obj) {
        return;
    }
    if let Some(obj) = interested_in_object_exit_only(world, t, obj) {
        on_trigger_exit_impl(world, t, obj);
    }
}

/// port: TriggerBase.OnTriggerExitImpl — a held object out; the last one runs `OnEmpty`.
#[crate::probe::hit]
pub fn on_trigger_exit_impl(world: &mut World, t: Entity, obj: TriggerObject) {
    {
        let Some(mut b) = trig_mut(world, t) else { return };
        let Some(c) = b.contents.as_mut() else { return };
        let Some(i) = c.iter().position(|o| *o == obj) else { return };
        c.remove(i);
    }
    on_object_removed(world, t, obj);
    if trig(world, t).and_then(|b| b.contents.as_ref()).is_none_or(|c| c.is_empty()) {
        on_empty(world, t);
    }
}

/// port: TriggerBase.RemoveEntity — every held object of `e` exits.
#[crate::probe::hit]
pub fn remove_entity(world: &mut World, t: Entity, e: Entity) {
    let Some(contents) = trig(world, t).and_then(|b| b.contents.clone()) else { return };
    for o in contents.into_iter().filter(|o| o.entity == Some(e)) {
        on_trigger_exit_impl(world, t, o);
    }
}

/// port: BaseEntity.RemoveFromTriggers — out of every trigger holding it.
#[crate::probe::hit]
pub fn remove_from_triggers(world: &mut World, e: Entity) {
    let Some(list) = world.get::<EntityTriggers>(e).map(|l| l.0.clone()) else { return };
    for t in list {
        if world.get_entity(t).is_ok() {
            remove_entity(world, t, e);
        }
    }
    if world.get::<EntityTriggers>(e).is_some_and(|l| l.0.is_empty()) {
        world.entity_mut(e).remove::<EntityTriggers>();
    }
}

/// `bounds.Expand(1f).Contains(ent.ClosestPoint(trigger position))`.
fn near(world: &World, b: &TriggerBase, e: Entity) -> bool {
    let Some((c, ext)) = b.bounds else { return true };
    let p = closest_point(world, e, b.position);
    let ext = ext + rsf_physics::v3(0.5, 0.5, 0.5);
    (p.x >= c.x - ext.x && p.x <= c.x + ext.x) && (p.y >= c.y - ext.y && p.y <= c.y + ext.y) && (p.z >= c.z - ext.z && p.z <= c.z + ext.z)
}

/// port: TriggerBase.CheckEntity — no entity or no collider passes.
#[crate::probe::hit]
pub fn check_entity(world: &World, t: Entity, e: Option<Entity>) -> bool {
    let (Some(e), Some(b)) = (e, trig(world, t)) else { return true };
    near(world, b, e)
}

/// port: TriggerBase.RemoveInvalidEntities — destroyed entities, and those beyond the expanded bounds.
#[crate::probe::hit]
pub fn remove_invalid_entities(world: &mut World, t: Entity) {
    let Some(b) = trig(world, t).filter(|b| b.bounds.is_some()).cloned() else { return };
    let b = &b;
    let Some(set) = b.entity_contents.as_ref().filter(|s| !s.is_empty()) else { return };
    let bad: Vec<Entity> = set.iter().copied().filter(|&e| world.get_entity(e).is_err() || !near(world, b, e)).collect();
    for e in bad {
        remove_entity(world, t, e);
    }
}

/// `TriggerBase.IsBeingDisabled`, set while `OnDisable` empties the trigger.
#[derive(Component, Debug, Clone, Copy)]
pub struct BeingDisabled;

/// port: TriggerBase.OnDisable — every held object exits, then `contents` is dropped.
/// TODO(exact): `Application.isQuitting`.
#[crate::probe::hit]
pub fn on_disable(world: &mut World, t: Entity) {
    let Some(contents) = trig(world, t).and_then(|b| b.contents.clone()) else { return };
    world.entity_mut(t).insert(BeingDisabled);
    for o in contents {
        on_trigger_exit_impl(world, t, o);
    }
    world.entity_mut(t).remove::<BeingDisabled>();
    if let Some(mut b) = trig_mut(world, t) {
        b.contents = None;
    }
}

/// port: TriggerBase.InterestedInObjectEnterOnly — `InterestedInObject` on TriggerBase.
#[crate::probe::hit]
pub fn interested_in_object_enter_only(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    interested_in_object(world, t, obj)
}

/// port: TriggerBase.InterestedInObjectExitOnly — `InterestedInObject` on TriggerBase.
#[crate::probe::hit]
pub fn interested_in_object_exit_only(world: &World, t: Entity, obj: TriggerObject) -> Option<TriggerObject> {
    interested_in_object(world, t, obj)
}

/// port: TriggerBase.SkipOnTriggerExit — false on TriggerBase.
#[crate::probe::hit]
pub fn skip_on_trigger_exit(_world: &World, _t: Entity, _obj: TriggerObject) -> bool {
    false
}
