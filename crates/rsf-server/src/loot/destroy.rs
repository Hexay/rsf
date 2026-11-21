//! A storage entity's `DoServerDestroy`: its inventory freed. IOEntity's half (Shutdown) is
//! `io::spawn::on_kill`.

use bevy_ecs::prelude::{Entity, World};

use super::{LootInventory, unsaved_held};
use crate::vector::{Cx, FromProbe, Json, Vector};

/// The class's `DoServerDestroy` of a killed entity.
pub fn on_destroy(world: &mut World, e: Entity) {
    super::fridge::do_server_destroy(world, e);
    if crate::deployable::ctx::is(world, e, "ContainerIOEntity") {
        container_io_destroy(world, e);
    } else {
        storage_destroy(world, e);
    }
}

/// port: StorageContainer.DoServerDestroy — `Pool.Free(inventory)`: each item still in it
/// removed (`Item.Remove`: its held entity killed).
#[crate::probe::hit]
fn storage_destroy(world: &mut World, e: Entity) {
    unsaved_held::kill(world, e);
    free_inventory(world, e);
}

/// port: ContainerIOEntity.DoServerDestroy — `Pool.Free(ref _inventory)`.
#[crate::probe::hit(vector = do_server_destroy)]
fn container_io_destroy(world: &mut World, e: Entity) {
    unsaved_held::kill(world, e);
    free_inventory(world, e);
}

fn free_inventory(world: &mut World, e: Entity) {
    let Some(LootInventory(c)) = world.entity_mut(e).take::<LootInventory>() else { return };
    for item in &c.items {
        crate::building::pay::remove_item(world, item);
    }
}

/// The vector harness's `ContainerIOEntity.DoServerDestroy` on `this`: `base` first (IOEntity's
/// Shutdown, `io::spawn::on_kill`, whose energy reads are the recorded calls), then the free.
/// Its record is opened here to span `base` (kill.rs runs that earlier, outside the hit fn).
fn do_server_destroy(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let ent = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    let _rec = crate::probe::open("ContainerIOEntity.DoServerDestroy", true, false, || None, |s| s.ent = ent);
    crate::io::spawn::on_kill(world, e);
    unsaved_held::kill(world, e);
    free_inventory(world, e);
    Ok(crate::vector::ret_json(world, None))
}
