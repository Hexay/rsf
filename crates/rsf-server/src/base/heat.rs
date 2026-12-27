//! A fire's heat and comfort: the prefab's `TriggerTemperature` / `TriggerComfort` (placebake
//! `--extra`) as the metabolism's trigger components, switched by `Flags.On` as the prefab's
//! `EntityFlag_Toggle` does.

use bevy_ecs::prelude::*;

use super::flags::{self, ON, RESERVED10};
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
    let on = flags::has(world, e, switch_flag(world, e));
    // the bake's offsets are root space; the sources never move
    let rot = crate::entity::bounds::rotation_of(world, e);
    if let Some((temperature, trigger_size, min_size, at)) = h.temperature {
        world.entity_mut(e).insert(TemperatureTrigger {
            temperature,
            trigger_size,
            min_size,
            offset: rot.rotate(v(at)),
            on,
        });
    }
    if let Some((trigger_size, base_comfort, min_comfort_range, at)) = h.comfort.filter(|_| !upgrade_comfort(world, e)) {
        world.entity_mut(e).insert(ComfortTrigger {
            trigger_size,
            base_comfort,
            min_comfort_range,
            offset: rot.rotate(v(at)),
            on,
        });
    }
}

/// The flag the triggers follow: SnowMachine's `tempTrigger` is active from EnableFogField to
/// FinishFogging (Reserved10's span), a fire's from `Flags.On`.
fn switch_flag(world: &World, e: Entity) -> i32 {
    if crate::deployable::ctx::is(world, e, "SnowMachine") { RESERVED10 } else { ON }
}

/// A workbench's comfort follows its upgrades (`workbench_upgrades::refresh_comfort`), no flag.
fn upgrade_comfort(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "Workbench")
}

/// port: EntityFlag_Toggle.DoUpdate (flag On) — the triggers follow the flag.
/// port: SnowMachine.EnableFogField — `tempTrigger.SetActive`.
/// port: SnowMachine.FinishFogging
#[crate::probe::hit]
pub fn sync(world: &mut World, e: Entity) {
    let on = flags::has(world, e, switch_flag(world, e));
    if let Some(mut t) = world.get_mut::<TemperatureTrigger>(e) {
        t.on = on;
    }
    if !upgrade_comfort(world, e)
        && let Some(mut c) = world.get_mut::<ComfortTrigger>(e)
    {
        c.on = on;
    }
}
