//! A fire's heat and comfort: the prefab's `TriggerTemperature` / `TriggerComfort` (placebake
//! `--extra`) as the metabolism's trigger components, switched by `Flags.On` as the prefab's
//! `EntityFlag_Toggle` does.

use bevy_ecs::prelude::*;

use super::flags::{self, ON};
use crate::building::BuildingDefs;
use crate::entity::Networkable;
use crate::metabolism::environment::{ComfortTrigger, TemperatureTrigger};
use crate::truth::Prefabs;

fn v([x, y, z]: [f32; 3]) -> rsf_physics::Vec3 {
    rsf_physics::v3(x, y, z)
}

/// Attaches the baked triggers (off unless the entity is on).
pub fn attach(world: &mut World, e: Entity) {
    let Some(path) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map(|p| p.path.to_ascii_lowercase())
    else {
        return;
    };
    let Some(h) = world
        .get_resource::<BuildingDefs>()
        .and_then(|d| d.extra.heat.get(&path).copied())
    else {
        return;
    };
    let on = flags::has(world, e, ON);
    if let Some((temperature, trigger_size, min_size, at)) = h.temperature {
        world.entity_mut(e).insert(TemperatureTrigger {
            temperature,
            trigger_size,
            min_size,
            offset: v(at),
            on,
        });
    }
    if let Some((trigger_size, base_comfort, min_comfort_range, at)) = h.comfort {
        world.entity_mut(e).insert(ComfortTrigger {
            trigger_size,
            base_comfort,
            min_comfort_range,
            offset: v(at),
            on,
        });
    }
}

/// port: EntityFlag_Toggle (flag On) — the triggers follow the flag.
#[crate::probe::hit]
pub fn sync(world: &mut World, e: Entity) {
    let on = flags::has(world, e, ON);
    if let Some(mut t) = world.get_mut::<TemperatureTrigger>(e) {
        t.on = on;
    }
    if let Some(mut c) = world.get_mut::<ComfortTrigger>(e) {
        c.on = on;
    }
}
