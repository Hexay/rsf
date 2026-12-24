//! `ModularCarOven` (a camper's barbecue): its module answers for looting and switching, water puts it out.

use bevy_ecs::prelude::*;

use super::oven;
use crate::entity::Networkable;
use crate::probe::{V, inventory};
use crate::vector::RpcRead;
use crate::vehicle::camper_loot::module_can_be_looted;
use crate::watch::Field;

pub fn is(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "ModularCarOven")
}

/// `ModuleParent`: vanilla caches it in `moduleParent` at the first read.
fn module_of(world: &World, e: Entity) -> Option<Entity> {
    crate::children::parent_of(world, e).filter(|&m| crate::deployable::ctx::is(world, m, "BaseVehicleModule"))
}

/// `ModuleParent != null && ModuleParent.CanBeLooted(player)`.
pub fn module_allows(world: &World, e: Entity, player: Entity) -> bool {
    module_of(world, e).is_some_and(|m| module_can_be_looted(world, m, player))
}

/// `WaterLevel.Test(transform.position, waves: true, volumes: false)`.
pub fn in_water(world: &mut World, e: Entity) -> bool {
    let (pos, _) = crate::entity::bounds::world_frame(world, e);
    crate::item_physics::live_water::water_info(world, pos, true, false).is_valid
}

/// port: ModularCarOven.SVSwitch — refused by its module or under water, before `BaseOven.SVSwitch`.
#[crate::probe::port(this = e)]
pub fn sv_switch(world: &mut World, player: Entity, e: Entity, msg: RpcRead) -> rsf_net::NetResult<()> {
    if module_allows(world, e, player) && !in_water(world, e) {
        let on = rsf_net::NetReader::new(&msg.0).bool()?;
        oven::sv_switch(world, player, e, on);
    }
    Ok(())
}

/// port: ModularCarOven.PlayerOpenLoot — its module's `CanBeLooted` before the base's plugin hook and toasts.
/// No caller names a `panelToOpen` for an oven.
#[crate::probe::port(this = e)]
pub fn player_open_loot(world: &mut World, player: Entity, e: Entity) -> bool {
    module_allows(world, e, player) && crate::loot::panel::open_storage(world, player, e, None)
}

/// port: ModularCarOven.OnCooked — a cook step under water ends in `StopCooking`; any other oven's does nothing.
#[crate::probe::hit(vector = on_cooked_vector)]
pub fn stops_after_cook(world: &mut World, e: Entity) -> bool {
    is(world, e) && in_water(world, e)
}

/// The cook step's end, which `rsf_deploy::ovens::cook` makes of the answer. The record has no node for the oven's
/// module, so its restored position is module-local: the call runs at the recorded world one.
fn on_cooked_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::entity::Transform;
    use crate::vector::{Cx, FromProbe, FromValue};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let node = v.pre.nodes.iter().find(|n| n.id == v.ent).ok_or("no node for this")?;
    let at = node.v.get("transform.position").and_then(rsf_physics::Vec3::from_value).ok_or("transform.position not recorded")?;
    let local = std::mem::replace(&mut world.get_mut::<Transform>(e).ok_or("no Transform")?.position, at.into());
    let stops = stops_after_cook(world, e);
    world.get_mut::<Transform>(e).ok_or("no Transform")?.position = local;
    if stops {
        oven::stop_cooking(world, e);
    }
    Ok(None)
}

fn storage_of(world: &World, e: Entity) -> Option<&crate::loot::LootInventory> {
    world.get(e).filter(|_| is(world, e))
}

inventory::submit! {
    Field {
        path: "_inventory.temperature",
        read: |w, e| storage_of(w, e).map(|i| V::from(i.0.temperature)),
        set: Some(|w, e, v| {
            let t = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            w.get_mut::<crate::loot::LootInventory>(e).ok_or("no inventory")?.0.temperature = t;
            Ok(())
        }),
    }
}

/// A stamp of `Oven`: vanilla's TimeSince, recorded as the `Time.time` it was zeroed at.
macro_rules! cook_stamp {
    ($path:literal, $field:ident) => {
        inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<oven::Oven>(e).filter(|_| is(w, e)).map(|o| V::F32(o.$field)),
                set: Some(|w, e, v| {
                    let at = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
                    w.get_mut::<oven::Oven>(e).ok_or("no oven")?.$field = at;
                    Ok(())
                }),
            }
        }
    };
}
cook_stamp!("lastCookUpdate", last_cook);
cook_stamp!("lastCookVisualsUpdate", last_cook_visuals);

inventory::submit! {
    Field {
        path: "temperature",
        read: |w, e| is(w, e).then(|| super::oven_model::model(w, e)).flatten().map(|o| V::Int(o.def.temperature.into())),
        set: None,
    }
}

inventory::submit! {
    Field {
        path: "panelName",
        read: |w, e| is(w, e).then(|| crate::deployable::ctx::prefab(w, e)?.fields.storage.as_ref().map(|s| V::Str(s.panel_name.clone())))?,
        set: None,
    }
}

inventory::submit! {
    Field {
        path: "moduleParent",
        read: |w, e| is(w, e).then(|| module_of(w, e)).flatten().and_then(|m| w.get::<Networkable>(m)).map(|n| V::Id(n.id.0)),
        set: Some(|w, e, v| {
            let parent = module_of(w, e).and_then(|m| w.get::<Networkable>(m)).map(|n| n.id.0);
            if v.is_null() || v.as_u64() == parent { Ok(()) } else { Err(format!("not its parent {parent:?}")) }
        }),
    }
}
