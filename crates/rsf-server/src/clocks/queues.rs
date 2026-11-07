//! The budgeted work queues and slow invokes of world entities, on vanilla's recorded ticks:
//! `MonumentBlocker.DecayTick`, `ItemModFoodSpoiling`'s spoil queue and `LivestockAnimal`'s needs
//! queue. Their phase and per-job dt come from vanilla's frame times (`TimeSince` is `Time.time`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::pins::{Needs, Tick};
use crate::entity::Transform;
use crate::entity::net_cached::with_query;
use crate::loot::LootInventory;
use crate::math::mathf;
use crate::populate::Spawner;
use crate::truth::livestock::LivestockFields;

/// `TerrainBiome.ARCTIC`.
const ARCTIC: i32 = 8;
const SLEEPING: u8 = 1;
const GRAZING: u8 = 2;
const TROUGH: u8 = 4;
const DRINKING: u8 = 8;

/// port: MonumentBlocker.DecayTick — the grace timer only: the decay hit past
/// `DecayGracePeriodMinutes` (720 min) is not ported.
pub fn decay_tick(timer: &mut f32, dt: f32) {
    *timer += dt;
}

/// `TerrainMeta.BiomeMap.GetBiome(pos, Arctic) > 0`: food there does not spoil.
fn arctic(world: &World, e: Entity) -> bool {
    let (Some(s), Some(t)) = (world.get_resource::<Spawner>(), world.get::<Transform>(e)) else {
        return false;
    };
    let l = s.layers();
    l.biome.biome(l.normalize(t.position.x), l.normalize(t.position.z), ARCTIC) > 0.0
}

/// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.RunJob → DeductTimeFromFoodItem, for the
/// frame's `(uid, dt)` jobs — food in a storage container, the arctic multiplier. Not ported:
/// refrigerators (`IFoodSpoilModifier`), the spoiled swap at 0 and food anywhere else (players,
/// world items, item contents).
pub fn spoil(world: &mut World, jobs: &[(u64, f32)]) {
    let holders: Vec<(Entity, Vec<u64>)> = with_query::<(Entity, &LootInventory), (), _>(world, |q, world| {
        q.iter(world).map(|(e, inv)| (e, inv.0.items.iter().map(|i| i.uid).collect())).collect()
    });
    let at: HashMap<u64, Entity> = holders.into_iter().flat_map(|(e, uids)| uids.into_iter().map(move |u| (u, e))).collect();
    for &(uid, dt) in jobs {
        let Some(&e) = at.get(&uid) else { continue };
        if arctic(world, e) {
            continue;
        }
        let Some(mut inv) = world.get_mut::<LootInventory>(e) else { continue };
        let Some(i) = inv.0.find(uid) else { continue };
        if let Some(d) = inv.0.items[i].instance_data.as_mut() {
            d.data_float -= dt;
        }
    }
}

/// port: NPCVendingMachine.HourCheck — the countdown only; the interval's end (`while < 0`:
/// `IntervalSeconds` from the wipe-scaled convars, sales data, map marker) is not ported.
pub fn hour_check(left: f32, since: f32) -> f32 {
    left - since
}

/// The loaded record's needs (`TickableNeed.LoadFrom`); a record without livestock state is a
/// fresh spawn: `InitShared`'s Fullness, PersonalSpace and Hydration at their starting values,
/// each due at once.
pub fn loaded_needs(world: &World, e: Entity) -> Needs {
    let saved = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.livestock_animal.as_deref());
    if let Some(l) = saved {
        return l.needs.iter().map(|n| (n.need_value, n.need_tick)).collect();
    }
    let f = world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.livestock.as_ref());
    f.map(|f| vec![(f.starting_fullness.clamp(0.0, 1.0), 0.0), (1.0, 0.0), (f.starting_hydration.clamp(0.0, 1.0), 0.0)])
        .unwrap_or_default()
}

/// port: LivestockAnimal.TickNeeds — the countdowns, decay and the grazing/drinking fill, with
/// the AI's state as recorded. Not ported: `TickCondition`, `TickPersonalSpace` (need 1: its
/// value stays), a trough's fill (`TakeTroughFullness`), and the queue's Familiarity, Frailty and
/// Lead ticks.
pub fn tick_needs(needs: &mut Needs, f: &LivestockFields, tick: &Tick, dt: f32) {
    let scale = if tick.has(SLEEPING) { f.sleeping_decay_scale } else { 1.0 };
    for (i, (value, next)) in needs.iter_mut().enumerate() {
        *next -= dt;
        if *next > 0.0 {
            continue;
        }
        let elapsed = f.need_tick_frequency - *next;
        *next = f.need_tick_frequency;
        let rate = match i {
            0 => f.fullness_decay_rate.max(0.0),
            2 => f.hydration_decay_rate.max(0.0),
            _ => continue,
        };
        let step = (f64::from(rate) * f64::from(elapsed) * f64::from(scale)) as f32;
        *value = mathf::move_towards(*value, 0.0, step);
    }
    if tick.has(GRAZING) && !tick.has(TROUGH)
        && let Some((value, _)) = needs.first_mut()
        && *value < 1.0
    {
        *value += (f.fullness_fill_rate * dt).min(1.0 - *value);
    }
    if tick.has(DRINKING)
        && let Some((value, _)) = needs.get_mut(2)
    {
        *value = mathf::move_towards(*value, 1.0, f.hydration_fill_rate * dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_need_decays_by_the_elapsed_period_when_its_countdown_runs_out() {
        let f = crate::truth::livestock::parse(&serde_json::json!({}), &["LivestockAnimal".into()]).unwrap();
        let mut needs = vec![(1.0, 0.5), (0.7, 3.0), (0.9, 0.2)];
        tick_needs(&mut needs, &f, &Tick { flags: Some(DRINKING), ..Default::default() }, 1.0);
        assert_eq!(needs[0], (1.0 - (f64::from(0.001f32) * 5.5) as f32, 5.0));
        assert_eq!(needs[1], (0.7, 2.0));
        assert_eq!(needs[2], (1.0, 5.0));
    }
}
