//! `BaseLiquidVessel` filling: `SendFilling` → `SetFilling` (the Open flag, the fill sounds)
//! and the `FillCheck` it repeats every 0.3 s, filling from the world's water. TODO: filling
//! from a faced `LiquidContainer` (none is found here), the different-liquid toast, and
//! `ServerInit`'s `InvokeRepeating(FillCheck, 1, 1)` that runs until the first `StopFilling`.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;

use super::throw::fields;
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::{Invoke, cancel, schedule_repeating};
use crate::entity::network::send_network_update_immediate;
use crate::entity::rpc::rpc_to_group;
use crate::entity::{NetworkDirty, Transform};
use crate::truth::StringPool;

/// `BaseEntity.Flags.Open`.
const OPEN: i32 = 0x8;
pub const FILL_PERIOD: f32 = 0.3;

/// `lastFillTime` (sim seconds; 0 at start).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LastFill(pub f32);

fn rpc(world: &mut World, e: Entity, name: &str) {
    let id = world.resource::<StringPool>().get(name);
    rpc_to_group(world, e, id, Vec::new());
}

/// `lastFillTime`'s clock.
fn now(world: &World) -> f32 {
    crate::sim::realtime(world)
}

fn last_fill(world: &World, e: Entity) -> f32 {
    world.get::<LastFill>(e).map_or(0.0, |l| l.0)
}

/// port: BaseLiquidVessel.SetFilling — `FlagsUpdateScope` sends an update only on a change.
#[crate::probe::hit]
pub fn set_filling(world: &mut World, vessel: Entity, filling: bool) {
    if let Some(mut h) = world.get_mut::<Held>(vessel) {
        let flags = if filling { h.flags | OPEN } else { h.flags & !OPEN };
        if flags != h.flags {
            h.flags = flags;
            world.entity_mut(vessel).insert(NetworkDirty);
        }
    }
    if filling {
        start_filling(world, vessel);
    } else {
        stop_filling(world, vessel);
    }
}

/// port: BaseLiquidVessel.StopFilling
#[crate::probe::hit]
pub fn stop_filling(world: &mut World, vessel: Entity) {
    rpc(world, vessel, "CLIENT_StopFillingSounds");
    cancel(world, vessel, Invoke::FillCheck);
}

/// port: BaseLiquidVessel.StartFilling — the world-fill effect and sounds when the last fill is
/// over 0.2 s old.
#[crate::probe::hit]
fn start_filling(world: &mut World, vessel: Entity) {
    let since = now(world) - last_fill(world, vessel);
    stop_filling(world, vessel);
    schedule_repeating(world, vessel, Invoke::FillCheck, 0.0);
    if since > 0.2 && can_fill_from_world(world, vessel) {
        let owner = owner_player(world, vessel);
        if let (Some(fx), Some(owner)) = (fields(world, vessel).and_then(|f| f.fill_from_world), owner) {
            let (zero, up) = (rsf_physics::Vec3::ZERO, rsf_physics::Vec3::UP);
            crate::combat::effects::run_on(world, &fx, owner, 0, zero, up, 0, 0);
        }
        rpc(world, vessel, "CLIENT_StartFillingSoundsWorld");
    }
    let t = now(world);
    world.entity_mut(vessel).insert(LastFill(t));
}

/// port: BaseLiquidVessel.CanFillFromWorld (no water volumes: never a non-natural one).
#[crate::probe::hit]
fn can_fill_from_world(world: &World, vessel: Entity) -> bool {
    owner_player(world, vessel).is_some_and(|o| crate::metabolism::environment::water_factor(world, o) >= 0.05)
}

/// port: BaseLiquidVessel.FillCheck — `fillMlPerSec` for the time since the last check, of the
/// water a metre under the owner; refused (and the clock kept) when the vessel holds another.
#[crate::probe::hit]
pub fn fill_check(world: &mut World, vessel: Entity) {
    let Some(owner) = owner_player(world, vessel) else {
        return;
    };
    let rate = fields(world, vessel).map_or(0.0, |f| f.fill_ml_per_sec);
    let ml = (now(world) - last_fill(world, vessel)) * rate;
    if can_fill_from_world(world, vessel) {
        let below = world.get::<Transform>(owner).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into())
            - rsf_physics::v3(0.0, 1.0, 0.0);
        let Some(water) = super::water::type_at(world, below) else {
            return;
        };
        if contents_slot0(world, owner, vessel).is_some_and(|(id, _)| id != water) {
            return;
        }
        add_liquid(world, owner, vessel, water, crate::math::mathf::floor_to_int(ml));
    }
    let t = now(world);
    world.entity_mut(vessel).insert(LastFill(t));
}

fn contents_slot0(world: &World, owner: Entity, vessel: Entity) -> Option<(i32, i32)> {
    let uid = world.get::<Held>(vessel)?.item_uid;
    let c = world.get::<PlayerInventory>(owner)?.containers.item(uid)?.contents.as_deref()?;
    c.slot(0).map(|i| (c.items[i].itemid, c.items[i].amount))
}

/// port: BaseLiquidVessel.AmountHeld
#[crate::probe::hit]
pub fn amount_held(world: &World, owner: Entity, vessel: Entity) -> i32 {
    contents_slot0(world, owner, vessel).map_or(0, |(_, amount)| amount)
}

/// port: BaseLiquidVessel.AddLiquid — a new stack in an empty vessel (no network update), else
/// the stack grows to the container's max; a merge into another liquid replaces it.
#[crate::probe::hit]
fn add_liquid(world: &mut World, owner: Entity, vessel: Entity, liquid: i32, amount: i32) {
    if amount <= 0 {
        return;
    }
    let Some(item) = world.get::<Held>(vessel).map(|h| h.item_uid) else {
        return;
    };
    let current = contents_slot0(world, owner, vessel);
    let merged = current.map(|(id, _)| super::water::merge(world, id, liquid));
    let fresh = match (current, merged) {
        (None, _) => crate::gather::give::create(world, liquid, amount),
        (Some((id, _)), Some(m)) if m != id => crate::gather::give::create(world, m, 0),
        _ => None,
    };
    let grew = world.resource_scope(|world, defs: Mut<crate::truth::ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(owner)?;
        let (c, i) = inv.containers.find(item)?;
        let top = &mut inv.containers.0[c];
        top.dirty = true;
        let contents = top.items[i].contents.as_deref_mut()?;
        contents.dirty = true;
        let Some((_, have)) = current else {
            // A stack that fits nowhere is removed (`item3.Remove()`).
            let _ = fresh.map(|f| crate::item::contents::move_into(contents, &defs, f));
            return None;
        };
        let total = (have + amount).mono_clamp(0, contents.max_stack_size);
        let k = contents.slot(0)?;
        match fresh {
            Some(mut m) => {
                contents.items.remove(k);
                m.amount = total;
                let _ = crate::item::contents::move_into(contents, &defs, m);
            }
            None => contents.items[k].amount = total,
        }
        Some(())
    });
    if grew.is_some() {
        send_network_update_immediate(world, vessel);
    }
}
