//! An entity's heat and comfort: its prefab's `TriggerTemperature` / `TriggerComfort` (components.json)
//! as the metabolism's trigger components, on while their GameObject is active.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::flags::{self, RESERVED10};
use crate::entity::Networkable;
use crate::metabolism::environment::{ComfortTrigger, TemperatureTrigger};
use crate::truth::components::Components;
use crate::truth::triggers::TriggerRecord;
use crate::truth::{PrefabInfo, Prefabs};

fn prefab(world: &World, e: Entity) -> Option<&PrefabInfo> {
    world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)
}

fn field(r: &TriggerRecord, name: &str) -> f32 {
    r.raw.get(name).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

/// TODO(exact): a sunlight blocker (the beach parasol); a prefab's second heat source (the deep sea cities).
fn temperature(c: &Components) -> Option<&TriggerRecord> {
    c.of_type("TriggerTemperature").find(|r| r.raw.get("sunlightBlocker").and_then(Value::as_bool) != Some(true))
}

fn comfort(c: &Components) -> Option<&TriggerRecord> {
    c.of_type("TriggerComfort").next()
}

/// Attaches the prefab's triggers.
/// TODO(exact): the offset of a source that turns (a camper module's barbecue).
pub fn attach(world: &mut World, e: Entity) {
    let Some(c) = prefab(world, e).map(|p| &p.components) else { return };
    let rot = crate::entity::bounds::rotation_of(world, e);
    let offset = |r: &TriggerRecord| rot.rotate(r.position.unwrap_or(rsf_physics::Vec3::ZERO));
    let heat = temperature(c).map(|r| TemperatureTrigger {
        temperature: field(r, "Temperature"),
        trigger_size: field(r, "triggerSize"),
        min_size: field(r, "minSize"),
        offset: offset(r),
        on: temperature_on(world, e, r, c),
    });
    let comfort = comfort(c).filter(|_| !upgrade_comfort(world, e)).map(|r| ComfortTrigger {
        trigger_size: field(r, "triggerSize"),
        base_comfort: field(r, "baseComfort"),
        min_comfort_range: field(r, "minComfortRange"),
        offset: offset(r),
        on: r.active_with(&c.flag_toggles, flags::get(world, e)),
    });
    if let Some(t) = heat {
        world.entity_mut(e).insert(t);
    }
    if let Some(t) = comfort {
        world.entity_mut(e).insert(t);
    }
}

/// SnowMachine's `tempTrigger` is active from EnableFogField to FinishFogging: Reserved10's span.
fn temperature_on(world: &World, e: Entity, r: &TriggerRecord, c: &Components) -> bool {
    if crate::deployable::ctx::is(world, e, "SnowMachine") {
        return flags::has(world, e, RESERVED10);
    }
    r.active_with(&c.flag_toggles, flags::get(world, e))
}

/// A workbench's comfort follows its upgrades (`workbench_upgrades::refresh_comfort`), no flag.
fn upgrade_comfort(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "Workbench")
}

/// port: EntityFlag_Toggle.DoUpdate — the triggers follow the GameObjects its events set.
/// port: SnowMachine.EnableFogField — `tempTrigger.SetActive`.
/// port: SnowMachine.FinishFogging
#[crate::probe::hit]
pub fn sync(world: &mut World, e: Entity) {
    let (has_heat, has_comfort) = (world.get::<TemperatureTrigger>(e).is_some(), world.get::<ComfortTrigger>(e).is_some());
    if !has_heat && !has_comfort {
        return;
    }
    let Some(c) = prefab(world, e).map(|p| &p.components) else { return };
    let heat = temperature(c).map(|r| temperature_on(world, e, r, c));
    let comfort = comfort(c).filter(|_| !upgrade_comfort(world, e)).map(|r| r.active_with(&c.flag_toggles, flags::get(world, e)));
    if let (Some(on), Some(mut t)) = (heat, world.get_mut::<TemperatureTrigger>(e)) {
        t.on = on;
    }
    if let (Some(on), Some(mut t)) = (comfort, world.get_mut::<ComfortTrigger>(e)) {
        t.on = on;
    }
}
