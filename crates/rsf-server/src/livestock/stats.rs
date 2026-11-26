//! port: LivestockAnimal.RequestAnimalStats (`IsVisible(3)`, `CallsPerSecond(2)`) — the stats
//! panel: needs, overgrazed ground, the caller's trust, age, yield, dung and sale value, sent
//! back as `OnReceivedAnimalStats`. Trust's gaps are `livestock::trust`'s.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LivestockAnimal, LivestockNeed};

use super::husbandry::{Animal, progress_in_tier, tier_for};
use crate::deployable::ctx::{Args, rpc_player};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::truth::{ItemDefinitions, Prefabs};

pub const REQUEST_ANIMAL_STATS: u32 = 3_418_655_327;

/// `LivestockAnimal.AgeTimerId`.
const AGE_TIMER: i32 = 1;

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if msg.name_id != REQUEST_ANIMAL_STATS {
        return Ok(false);
    }
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id) else { return Ok(false) };
    if !crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    if let Some(stats) = stats(world, player, target)
        && let Ok(bytes) = stats.to_bytes()
    {
        rpc_player(world, target, player, "OnReceivedAnimalStats", Args(bytes));
    }
    Ok(true)
}

fn saved(world: &World, e: Entity) -> ProtoEntity {
    world.get::<Restored>(e).map(|r| r.0.clone()).unwrap_or_default()
}

/// port: Rust.Ai.Gen2.LivestockAnimal.SpeciesSaleScale — 1 without a species. Gotcha: also 1 when
/// livestockspecies.json is absent, though vanilla's sheep species has 0.6.
#[crate::probe::hit]
fn species_sale_scale(world: &World, e: Entity) -> f32 {
    super::grow::species(world, e).map_or(1.0, |s| s.sale_value_scale.max(0.0))
}

fn stats(world: &mut World, player: Entity, e: Entity) -> Option<LivestockAnimal> {
    let info = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))?;
    let f = info.fields.livestock.clone()?;
    let max = info.start_health.unwrap_or_default();
    let rec = saved(world, e);
    let l = rec.livestock_animal.as_deref().cloned().unwrap_or_default();
    let sv = super::sync::of(world, e);
    let health = match world.get::<crate::combat::hurt::Combat>(e) {
        Some(c) => c.health,
        None => rec.base_combat.as_deref().map_or(max, |c| c.health),
    };
    let loaded = world.get_resource::<crate::persist::clocks::LoadedAt>().map_or(0.0, |l| l.time);
    let now = world.resource::<crate::sim::SimTime>().seconds();
    // PersistentTimer.Remaining: its TimeUntil set at the load.
    let age_left = l.timers.iter().find(|t| t.id == AGE_TIMER).map(|t| ((loaded + t.remaining) - now).max(0.0));
    // get_Condition: health plus TickCondition's unsent part.
    let health = (f64::from(health) + f64::from(super::condition::unsent_health(world, e))) as f32;
    let a = Animal { f: &f, genes: sv.genes, condition: if max > 0.0 { (health / max).clamp(0.0, 1.0) } else { 0.0 }, age_left, bred: l.mother.0 != 0, species_sale: species_sale_scale(world, e) };
    let pos = world.get::<Transform>(e).map(|t| t.position).unwrap_or_default();
    let trust = super::trust::trust_of(world, player, e);
    let item = |w: &World, name: &str| w.resource::<ItemDefinitions>().by_name(name).map_or(0, |d| d.itemid);
    let mut out = LivestockAnimal {
        needs: crate::clocks::needs(world, e).into_iter().map(|(need_value, need_tick)| LivestockNeed { need_value, need_tick }).collect(),
        overgrazed: super::overgrazed::is_overgrazed(world, pos),
        trust_tier: tier_for(trust, &super::husbandry::trust(world)),
        trust_progress: progress_in_tier(trust, &super::husbandry::trust(world)),
        age_seconds: a.age_seconds(),
        age_fraction: a.age_fraction(),
        sale_value_scale: a.sale_value(),
        // Pooled strings start empty, not null: vanilla's payload carries both.
        name_locale: Some(String::new()),
        line_stem: Some(String::new()),
        ..Default::default()
    };
    if let Some(y) = a.yield_now() {
        (out.yield_item_id, out.yield_amount, out.yield_interval, out.yield_fraction) = (item(world, &y.item), y.amount, y.interval, y.best_of_breed);
    }
    if let Some((dung, interval, best)) = a.dung() {
        (out.dung_interval, out.dung_fraction, out.dung_item_id) = (interval, best, item(world, dung));
    }
    Some(out)
}
