//! `ItemModAssociatedEntity<T>`: an entity created with an item (a phone's
//! `mobileinventory.entity`), named by `instanceData.subEntity` and parented to whatever holds the
//! item — its owner player, else unparented at the origin. Not limited: its parent's viewers see it.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::ItemInstanceData;

use super::groups::switch_group;
use super::network::{send_network_group_change, send_network_update_immediate};
use super::{NetId, NetIndex, Networkable};
use crate::base::slots::Child;
use crate::item::Item;
use crate::math::Vec3;
use crate::truth::ItemDefinitions;
use crate::truth::associated::AssociatedDef;
use crate::truth::items::def_flags;

fn def(world: &World, itemid: i32) -> Option<AssociatedDef> {
    world.resource::<ItemDefinitions>().get(itemid)?.associated
}

// Gotcha: a thread-local, not a Resource (a new resource reorders queries).
thread_local!(static FROM_SAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// Runs `f` creating no associated entities when `on`: a replay's pre-window unsaved spawn (a
/// spawn group's crate) re-rolls its loot, and every associated entity alive at the window start
/// is already in the window save (vanilla saves them whatever holds the item).
pub fn from_save<R>(world: &mut World, on: bool, f: impl FnOnce(&mut World) -> R) -> R {
    let was = FROM_SAVE.replace(on);
    let r = f(world);
    FROM_SAVE.set(was);
    r
}

/// port: ItemModAssociatedEntity.OnItemCreated → CreateAssociatedEntity — none when the item
/// already carries instance data; spawned at the origin, its id in `instanceData.subEntity`.
#[crate::probe::hit]
pub fn on_item_created(world: &mut World, item: &mut Item) {
    if def(world, item.itemid).is_some_and(|d| d.auto_create) && !FROM_SAVE.get() {
        create(world, item);
    }
}

/// `ItemModSign` on the item's definition.
pub fn is_sign(world: &World, itemid: i32) -> bool {
    def(world, itemid).is_some_and(|d| d.sign)
}

/// `ItemModCassette` on the item's definition.
pub fn is_cassette(world: &World, itemid: i32) -> bool {
    def(world, itemid).is_some_and(|d| d.cassette)
}

/// port: ItemModAssociatedEntity.GetEntityForParenting — of an item inside `holder`, whose own owner is `owner`: a backpack
/// passes that on, any other item only its held entity, to those that allow it.
#[crate::probe::hit]
pub fn entity_inside(world: &World, itemid: i32, holder: &Item, owner: Option<Entity>) -> Option<Entity> {
    if world.resource::<ItemDefinitions>().get(holder.itemid).is_some_and(|d| d.has_flag(def_flags::BACKPACK)) {
        return owner;
    }
    def(world, itemid).filter(|d| d.allow_held_entity_parenting)?;
    world.resource::<NetIndex>().0.get(&NetId(holder.held_entity)).copied()
}

/// port: ItemModAssociatedEntity.CreateAssociatedEntity(Item)
#[crate::probe::hit]
pub fn create(world: &mut World, item: &mut Item) -> Option<Entity> {
    let d = def(world, item.itemid)?;
    if item.instance_data.is_some() {
        return None;
    }
    let one = Vec3::new(1.0, 1.0, 1.0);
    let e = super::spawn::create_prefab(world, d.prefab, Vec3::ZERO, Vec3::ZERO, one)?;
    crate::deployable::media::cassette::assign_preload_content(world, e);
    crate::deployable::electric::server_init(world, e);
    send_network_update_immediate(world, e);
    let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    item.instance_data = Some(Box::new(ItemInstanceData {
        sub_entity: NetworkableId(id),
        ..Default::default()
    }));
    Some(e)
}

/// port: ItemModAssociatedEntity.GetAssociatedEntity(Item,bool)
#[crate::probe::hit]
pub fn entity_of(world: &World, item: &Item) -> Option<Entity> {
    def(world, item.itemid)?;
    let id = item.instance_data.as_ref()?.sub_entity.0;
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// port: ItemModAssociatedEntity.UpdateParent — `parent` is `GetEntityForParenting` (the owner
/// player); without one, `AllowNullParenting` unparents it. A parent not yet spawned (a corpse
/// taking the items) counts as none.
#[crate::probe::hit]
pub fn update_parent(world: &mut World, item: &Item, parent: Option<Entity>) {
    let (Some(e), Some(d)) = (entity_of(world, item), def(world, item.itemid)) else {
        return;
    };
    let to = parent
        .and_then(|p| world.get::<Networkable>(p))
        .and_then(|n| Some((n.id, n.group?)));
    if to.is_some() || d.allow_null_parenting {
        set_parent(world, e, to);
    }
    if d.owned_by_parent {
        let player = parent.filter(|_| to.is_some());
        if player.is_none_or(|p| world.get::<super::player::Player>(p).is_some()) {
            let owner = player.map_or(0, |p| crate::deployable::ctx::userid(world, p));
            super::state_port::set_owner_id(world, e, owner);
        }
    }
}

/// port: BaseEntity.SetParent(BaseEntity,bool,bool) (entity, worldPositionStays: false, sendImmediate: true) — the child
/// keeps its zero local pose; `UpdateNetworkGroup` takes the parent's group (unparented: the
/// origin's cell), then the snapshot goes out now.
#[crate::probe::hit]
fn set_parent(world: &mut World, e: Entity, parent: Option<(NetId, u32)>) {
    let was = crate::children::parent_of(world, e);
    crate::children::links::relink(world, e, was, None);
    let onto = parent.and_then(|(id, _)| world.resource::<NetIndex>().0.get(&id).copied());
    crate::deployable::media::cassette::on_parent_changing(world, e, onto);
    let group = match parent {
        Some((id, group)) => {
            world.entity_mut(e).insert(Child { parent: id, bone: 0 });
            group
        }
        None => {
            world.entity_mut(e).remove::<Child>();
            crate::children::parenting::clear_saved_parent(world, e);
            super::regroup::grid_group(world, e)
        }
    };
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
    send_network_update_immediate(world, e);
}

/// port: ItemModAssociatedEntity.OnRemove — the entity dies with the item.
#[crate::probe::hit]
pub fn on_remove(world: &mut World, item: &Item) {
    if let Some(e) = entity_of(world, item) {
        super::kill::kill(world, e);
    }
}
