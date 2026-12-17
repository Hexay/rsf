//! `Beehive` wired onto [`beehive_port`]: ServerInit, OnItemAddedOrRemoved, HiveUpdateTick, Load/Save.
//! TODO(exact): the growth and honeycomb invokes (StartHive, a nucleus in slot 0), OnDeployed's
//! CheckNucleus, theft anger (needs `LastLootedBy`), heat/neighbour/splash callbacks.

use bevy_ecs::prelude::*;
use rsf_farm::rng::UnityRandom as FarmRandom;
use rsf_physics::{Vec3, quat, v3};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, ItemInstanceData};

use super::beehive_port::{self as port, BeeEffect, BeeInvoke, BeeSenses, BeehiveState, NucleusSlot};
use crate::deployable::{Timer, ctx};
use crate::entity::save::SaveInfo;
use crate::item::container::Accept;
use crate::loot::LootInventory;
use crate::rand::{self, SiteRng, UnityRandom};
use crate::truth::ItemDefinitions;

const SITE: &str = "Beehive.CalculateQualifiers";

/// `Beehive`'s server fields.
#[derive(Component, Debug, Clone, Default)]
pub struct Beehive(pub BeehiveState);

/// Runs beehive_port::server_init after StorageContainer.ServerInit (the inventory, and `Load` from disk).
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "Beehive") {
        return;
    }
    set_item_filter(world, e);
    let mut s = BeehiveState { flags: ctx::flags(world, e), ..Default::default() };
    let saved = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.beehive.as_deref()).cloned();
    if let Some(saved) = &saved {
        port::load(&mut s, true, Some(saved));
    }
    let slot = Some(nucleus_slot(world, e));
    let out = with_senses(world, e, &mut s, |s, now, g, senses| port::server_init(s, slot.flatten(), now, g, senses));
    // SendNetworkUpdate before Spawn is a no-op in vanilla.
    finish(world, e, s, out, false);
}

/// `Beehive.ItemFilter` on the inventory `CreateInventory` made.
fn set_item_filter(world: &mut World, e: Entity) {
    let Some(names) = ctx::prefab(world, e).map(|p| p.fields.base.storage_allowed_item.clone()) else { return };
    let defs = world.resource::<ItemDefinitions>();
    let id = |n: &Option<String>| n.as_deref().and_then(|n| defs.by_name(n)).map_or(0, |d| d.itemid);
    let accept = Accept::Beehive { slot0: id(&names[0]), rest: id(&names[1]) };
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.accept = accept;
    }
}

/// Inventory slot 0 (`None`: empty).
fn nucleus_slot(world: &World, e: Entity) -> Option<NucleusSlot> {
    let inv = &world.get::<LootInventory>(e)?.0;
    let item = &inv.items[inv.slot(0)?];
    let nucleus = ctx::prefab(world, e).and_then(|p| p.fields.base.storage_allowed_item[0].clone());
    let defs = world.resource::<ItemDefinitions>();
    Some(NucleusSlot {
        // TODO(exact): `ItemModBeehiveNucleus` is not in the dump; the hive's `allowedItem` carries it.
        is_nucleus: nucleus.as_deref().and_then(|n| defs.by_name(n)).is_some_and(|d| d.itemid == item.itemid),
        instance_data: item.instance_data.as_ref().map(|d| (d.data_int, d.data_float)),
    })
}

/// Runs `f` with the hive's engine reads and the qualifiers' Random stream.
fn with_senses<R>(
    world: &mut World,
    e: Entity,
    s: &mut BeehiveState,
    f: impl FnOnce(&mut BeehiveState, f32, &mut FarmRandom, &BeeSenses) -> R,
) -> R {
    let site = rand::take(world, SITE);
    // TODO(exact): a non-Unity site stream draws from a fixed local state.
    let mut g = FarmRandom {
        s: match &site {
            SiteRng::Unity(g) => g.s,
            _ => UnityRandom::init_state(0).s,
        },
    };
    let now = ctx::now(world);
    let out = {
        let w: &World = world;
        let p = w.get::<crate::entity::Transform>(e).map_or(v3(0.0, 0.0, 0.0), |t| v3(t.position.x, t.position.y, t.position.z));
        let cx = crate::building::Cx::new(w);
        let inside = |pos: Vec3, dirs: &[Vec3]| {
            cx.as_ref().is_none_or(|cx| crate::building::rays::inside_mod_is_outside(cx, pos, quat(0.0, 0.0, 0.0, 1.0), dirs))
        };
        let senses = BeeSenses {
            // TODO(exact): no Climate before the first tod tick; 15 °C as vanilla's default hour.
            climate_temperature: crate::metabolism::climate::temperature(w, p).unwrap_or(15.0),
            artificial_temperature: crate::farming::artificial::temperature(w, p),
            // TODO(exact): NpcFireManager is not ported.
            fires_around: 0,
            is_outside: crate::privilege::outside::is_outside(w, e),
            rain: crate::metabolism::weather::rain(w, p),
            inside_mod_is_outside: &inside,
            position: p,
        };
        f(s, now, &mut g, &senses)
    };
    match site {
        SiteRng::Unity(mut own) => {
            own.s = g.s;
            rand::put(world, SITE, SiteRng::Unity(own));
        }
        other => rand::put(world, SITE, other),
    }
    out
}

/// Writes the state back, the flags it changed, and the effects.
fn finish(world: &mut World, e: Entity, s: BeehiveState, out: Vec<BeeEffect>, spawned: bool) {
    let old = ctx::flags(world, e);
    for bit in (0..31).map(|b| 1 << b).filter(|b| (old ^ s.flags) & b != 0) {
        ctx::set_local(world, e, bit, s.flags & bit != 0);
    }
    world.entity_mut(e).insert(Beehive(s));
    for fx in out {
        match fx {
            BeeEffect::SendNetworkUpdate if spawned => ctx::update(world, e),
            BeeEffect::SendNetworkUpdate => {}
            BeeEffect::InvokeRepeating { what: BeeInvoke::HiveUpdateTick, delay, repeat } => {
                ctx::invoke_repeating(world, e, Timer::HiveUpdateTick, delay, repeat);
            }
            // TODO(exact): UpdateGrowthRate / GenerateHoneyComb invokes.
            BeeEffect::InvokeRepeating { .. } | BeeEffect::CancelInvoke(_) => {}
            BeeEffect::SetNucleusData(xp) => {
                if let Some(mut inv) = world.get_mut::<LootInventory>(e)
                    && let Some(i) = inv.0.slot(0)
                {
                    inv.0.items[i].instance_data = Some(Box::new(ItemInstanceData { data_int: xp, ..Default::default() }));
                    inv.0.dirty = true;
                }
            }
        }
    }
}

/// Runs beehive_port::hive_update_tick (repeating 1 s).
pub fn hive_update_tick(world: &mut World, e: Entity) {
    ctx::rearm(world, e, Timer::HiveUpdateTick, 1.0);
    let Some(Beehive(mut s)) = world.get::<Beehive>(e).cloned() else { return };
    s.flags = ctx::flags(world, e);
    let out = port::hive_update_tick(&mut s, ctx::now(world));
    finish(world, e, s, out, true);
}

/// port: Beehive.OnItemAddedOrRemoved — CheckNucleus, then HasBees (Local), then StopHive when full.
#[crate::probe::hit]
pub fn on_item_added_or_removed(world: &mut World, e: Entity) {
    let Some(Beehive(mut s)) = world.get::<Beehive>(e).cloned() else { return };
    s.flags = ctx::flags(world, e);
    let slot = world.get::<LootInventory>(e).map(|_| nucleus_slot(world, e));
    let mut out = with_senses(world, e, &mut s, |s, now, g, senses| port::check_nucleus(s, slot, now, g, senses));
    let checked = s.flags;
    let honeycomb = ctx::prefab(world, e).and_then(|p| p.fields.base.storage_allowed_item[1].clone());
    let defs = world.resource::<ItemDefinitions>();
    let comb = honeycomb.as_deref().and_then(|n| defs.by_name(n)).map_or(0, |d| d.itemid);
    let (amount, full) = world.get::<LootInventory>(e).map_or((0, false), |inv| {
        let c = &inv.0;
        let partial = c.items.iter().any(|i| i.amount < c.max_stackable(i));
        (c.items.iter().filter(|i| i.itemid == comb).map(|i| i.amount).sum::<i32>(), c.is_full() && !partial)
    });
    let has_bees = amount > 0 && s.has_nucleus;
    s.flags = if has_bees { s.flags | port::HAS_BEES } else { s.flags & !port::HAS_BEES };
    if full {
        out.extend(port::stop_hive(&mut s));
    } else if s.flags != checked {
        out.push(BeeEffect::SendNetworkUpdate);
    }
    finish(world, e, s, out, true);
}

/// The hive's part of `Save` (beehive_port::save).
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(Beehive(s)) = world.get::<Beehive>(e) {
        msg.beehive = Some(Box::new(port::save(s, info.for_disk)));
    }
}
