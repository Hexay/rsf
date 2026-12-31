//! `TrainCarUnloadable`: what a wagon carries, who may look at it, and what it saves of it.
//! TODO(exact): the ore's collider scale (`SetVisualOreLevel`); `lootContainers` (the loot wagon's crates) stay unlocked and drop nothing;
//! `TrainCar.DoServerDestroy`'s drop of `itemStorageInstance`.

use bevy_ecs::prelude::*;

use crate::combat::state::is_dead;
use crate::deployable::ctx;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex};
use crate::item::ItemContainer;
use crate::item::container_flags::IS_LOCKED;
use crate::loot::add_item::{LimitStack, add_item};
use crate::rpc_surface::{Guard, guards::test};
use crate::truth::trains::TrainTracks;
use crate::truth::wagon_loot::{LootOption, WagonLoot};

pub const CLASS: &str = "TrainCarUnloadable";
const STORAGE: &str = "storagePrefab";

fn truth(world: &World) -> Option<&WagonLoot> {
    world.get_resource::<TrainTracks>()?.wagon_loot.as_ref()
}

fn loot_type_index(world: &World, car: Entity) -> Option<i32> {
    Some(world.get::<Restored>(car)?.0.base_train.as_deref()?.loot_type_index)
}

/// port: TrainCarUnloadable.TryGetLootType
#[crate::probe::hit]
pub fn try_get_loot_type(world: &World, car: Entity) -> Option<LootOption> {
    truth(world)?.from_index(loot_type_index(world, car)?).cloned()
}

/// port: TrainCarUnloadable.GetStorageContainer
#[crate::probe::hit]
pub fn get_storage_container(world: &World, car: Entity) -> Option<Entity> {
    let id = crate::vehicle::loot::storage_id(world, car, STORAGE)?;
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// port: TrainCarUnloadable.GetOrePercent — `None` without traincars.json or the storage: the saved value stands.
/// TODO(exact): vanilla says 0 without a storage; ours lacks one only where a recording holds the wagon alone.
#[crate::probe::hit]
pub fn get_ore_percent(world: &World, car: Entity) -> Option<f32> {
    let option = try_get_loot_type(world, car)?;
    let storage = get_storage_container(world, car)?;
    Some(crate::loot::source::get(world, None, storage).map_or(0.0, |c| {
        let n = crate::item::take::amount(c, world.resource::<crate::truth::ItemDefinitions>(), option.itemid, true);
        option.percent(n)
    }))
}

/// port: TrainCarUnloadable.IsEmpty
#[crate::probe::hit]
pub fn is_empty(world: &World, car: Entity) -> bool {
    let saved = || world.get::<Restored>(car).and_then(|r| r.0.base_train.as_deref()).map(|b| b.loot_percent);
    ctx::is(world, car, CLASS) && get_ore_percent(world, car).or_else(saved) == Some(0.0)
}

/// port: TrainCarUnloadable.CanBeLooted
#[crate::probe::hit]
pub fn can_be_looted(world: &World, car: Entity) -> bool {
    !is_dead(world, car) && !is_empty(world, car)
}

/// port: TrainCarUnloadable.Save
#[crate::probe::hit]
pub fn save(world: &World, car: Entity, _info: SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if let (Some(b), Some(percent)) = (msg.base_train.as_deref_mut(), get_ore_percent(world, car)) {
        b.loot_percent = percent;
    }
}

/// port: TrainCarUnloadable.OnChildAdded — a fresh wagon's storage. A loaded one keeps what it was saved with.
#[crate::probe::hit]
pub fn on_child_added(world: &mut World, car: Entity) {
    if !ctx::is(world, car, CLASS) || is_dead(world, car) {
        return;
    }
    if let Some(storage) = get_storage_container(world, car) {
        fill_with_loot(world, car, storage);
    }
}

/// port: TrainCarUnloadable.FillWithLoot
#[crate::probe::hit]
pub fn fill_with_loot(world: &mut World, car: Entity, storage: Entity) {
    let wagon_type = crate::vehicle::prefab(world, car).and_then(|i| i.fields.vehicle.as_ref()?.wagon_type.clone());
    let (Some(wagon_type), Some(options)) = (wagon_type, truth(world).cloned()) else { return };
    let picked = options.get_loot_option(&wagon_type, || crate::rand::unpinned_value(world, "TrainWagonLootData.GetLootOption"));
    let Some((index, option)) = picked else { return };
    let amount = crate::rand::unpinned_range_int(world, "TrainCarUnloadable.FillWithLoot", option.min, option.max);
    if let Some(b) = world.get_mut::<Restored>(car).and_then(|r| r.into_inner().0.base_train.as_deref_mut()) {
        b.loot_type_index = index;
    }
    crate::admin::containers::with_inventory(world, storage, |w, c: &mut ItemContainer| {
        crate::admin::containers::clear(w, c);
        crate::item::removes::do_removes(w);
        add_item(w, Some(storage), c, option.itemid, amount, LimitStack::All);
        c.flags |= IS_LOCKED;
        c.dirty = true;
    });
    crate::entity::network::send_network_update(world, car);
}

/// port: TrainCarUnloadable.RPC_Open
#[crate::probe::hit]
fn rpc_open(world: &mut World, car: Entity, player: Entity) {
    if !can_be_looted(world, car) {
        tracing::debug!(target: "rsf_server::validate", "RPC_Open: the wagon is empty or dead");
        return;
    }
    if let Some(storage) = get_storage_container(world, car) {
        crate::loot::panel::player_open_loot(world, player, storage);
    }
}

/// `RPC_Open` of a wagon; other classes have their own.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &rsf_net::RpcMessage) -> Result<bool, RpcError> {
    if !ctx::is(world, target, CLASS) || world.resource::<crate::truth::StringPool>().get("RPC_Open") != msg.name_id {
        return Ok(false);
    }
    if test(world, player, target, msg.name_id, Guard::distance(3.0)) {
        rpc_open(world, target, player);
    } else {
        tracing::debug!(target: "rsf_server::validate", "RPC_Open: attribute guard");
    }
    Ok(true)
}
