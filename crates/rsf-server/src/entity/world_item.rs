//! Items in the world: `Item.Drop` → `DroppedItem` (`generic_world.prefab`).

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    Entity as ProtoEntity, UpdateItem, WorldItem as ProtoWorldItem,
};

use super::groups::switch_group;
use super::rpc::rpc_to_group;
use super::save::SaveInfo;
use super::invoke::Invoke;
use crate::conn::convars;
use crate::truth::StringPool;
use super::{NetIds, NetIndex, Networkable, Transform};
use crate::item::Item;
use crate::item::save::save_item_with;
use crate::math::Vec3;
use crate::sim::SimTime;
use crate::truth::Prefabs;

pub const GENERIC_WORLD_PREFAB: &str = "assets/prefabs/misc/burlap sack/generic_world.prefab";

/// `WorldItem.item`, and whether its `Item.worldEnt` is set: [`WorldItem::created`] leaves it unset
/// until [`set_world_entity`]. Then `pickupStartTime`, and `DroppedItem`'s `lastGood…` (`None`: `!hasLastPos`).
#[derive(Component, Debug, Clone)]
pub struct WorldItem(pub Item, pub bool, pub f32, pub Option<crate::item_physics::valid_position::LastGood>);

impl WorldItem {
    pub fn new(item: Item) -> Self {
        Self(item, true, 0.0, None)
    }

    /// Item.CreateWorldObject's: InitializeItem's `SetWorldEntity(this)` runs before Spawn, while
    /// the entity isn't valid, so it clears `worldEnt`.
    pub fn created(item: Item) -> Self {
        Self(item, false, 0.0, None)
    }
}

/// port: Item.SetWorldEntity — CreateWorldObject's, after Spawn (whose snapshot went without
/// `worldEntity`); its MarkDirty → WorldItem.OnItemDirty's InvalidateNetworkCache.
#[crate::probe::hit]
pub fn set_world_entity(world: &mut World, e: Entity) {
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.1 = true;
    }
    super::net_cache::invalidate(world, e);
}

/// `Item.Drop` at rest: falls from `pos` (`item_physics`).
pub fn drop(world: &mut World, item: Item, pos: Vec3) -> Option<Entity> {
    drop_moving(world, item, pos, rsf_physics::Vec3::ZERO)
}

/// `server.itemdespawn`.
pub fn itemdespawn(world: &World) -> f32 {
    convars::float(world, "server.itemdespawn", 300.0)
}

/// `server.itemdespawn_quick`.
pub fn itemdespawn_quick(world: &World) -> f32 {
    convars::float(world, "server.itemdespawn_quick", 30.0)
}

/// port: Item.GetDespawnDuration
#[crate::probe::hit]
pub fn despawn_duration(world: &World, item: &Item) -> f32 {
    let defs = world.resource::<crate::truth::ItemDefinitions>();
    let mult = |i: &Item| defs.get(i.itemid).map_or(1, |d| d.despawn_multiplier.max(1));
    if defs.get(item.itemid).is_some_and(|d| d.quick_despawn) {
        return itemdespawn_quick(world);
    }
    let contents: i32 = item.contents.iter().flat_map(|c| c.items.iter()).map(mult).sum();
    let most = convars::int(world, "server.itemdespawn_container_max_multiplier", 24);
    mult(item).max(contents).min(most) as f32 * itemdespawn(world)
}

/// A new DroppedItem's invokes before Spawn's group and snapshot: InitializeItem → DoItemNetworking,
/// then ServerInit's position tick and IdleDestroy, then PostInitShared's world model (its Buoyancy's Awake).
/// Gotcha: Spawn's tail queues its own after them.
pub fn initialize_invokes(world: &mut World, e: Entity) {
    super::invoke_lockstep::send_item_update(world, e);
    crate::spawn_group::position_tick_spawned(world, e);
    start_despawn(world, e);
    crate::item_physics::buoyant::awake(world, e);
}

/// port: DroppedItem.ServerInit's `Invoke(IdleDestroy, GetDespawnDuration())`.
#[crate::probe::hit]
pub fn start_despawn(world: &mut World, e: Entity) {
    let Some(d) = world.get::<WorldItem>(e).map(|w| despawn_duration(world, &w.0)) else {
        return;
    };
    let after = crate::populate::pinned::despawn_after(world, e, d);
    super::invoke_lockstep::invoke(world, e, Invoke::IdleDestroy, after);
}

/// port: DroppedItem.IdleDestroy — `DestroyItem` (its held entity goes: ItemModEntity.OnRemove),
/// then `Kill`. No buried-items registry.
#[crate::probe::hit]
pub fn idle_destroy(world: &mut World, e: Entity) {
    if let Some(item) = world.get::<WorldItem>(e).map(|w| w.0.clone()) {
        crate::building::pay::remove_item(world, &item);
    }
    super::kill::kill(world, e);
}

/// port: Item.Drop → CreateWorldObject + SetVelocity — a DroppedItem holding `item` at `pos`,
/// falling with `velocity` (`item_physics`).
#[crate::probe::hit]
pub fn drop_moving(
    world: &mut World,
    item: Item,
    pos: Vec3,
    velocity: rsf_physics::Vec3,
) -> Option<Entity> {
    drop_turned(world, item, pos, velocity, None)
}

/// `drop_moving` with Drop's `rotation` argument (`None`: `default(Quaternion)`).
pub fn drop_turned(
    world: &mut World,
    item: Item,
    pos: Vec3,
    velocity: rsf_physics::Vec3,
    rotation: Option<rsf_physics::Quat>,
) -> Option<Entity> {
    drop_from(world, item, None, pos, velocity, rotation)
}

/// `drop_moving` of an item just taken out of `holder`'s (a player's or box's) slot `slot`: vanilla's Drop makes the
/// world item while the holder still has the item, and only then runs `RemoveFromContainer`.
pub fn drop_held(
    world: &mut World,
    mut item: Item,
    (holder, slot): (Entity, i32),
    pos: Vec3,
    velocity: rsf_physics::Vec3,
) -> Option<Entity> {
    item.position = slot;
    let release = world.get::<super::inventory::PlayerInventory>(holder).is_some();
    drop_from(world, item, Some(HeldBy { onto: Some(holder), release }), pos, velocity, None)
}

/// [`drop_held`] of an item that was inside `parent` (a backpack, a gun, a recorder), which `holder` has.
pub fn drop_nested(
    world: &mut World,
    mut item: Item,
    (holder, parent, slot): (Entity, &Item, i32),
    pos: Vec3,
    velocity: rsf_physics::Vec3,
) -> Option<Entity> {
    item.position = slot;
    let flags = crate::truth::items::def_flags::BACKPACK;
    let backpack = world.resource::<crate::truth::ItemDefinitions>().get(parent.itemid).is_some_and(|d| d.has_flag(flags));
    let onto = backpack.then_some(holder);
    let release = parent.held_entity != 0 || world.get::<super::inventory::PlayerInventory>(holder).is_some();
    drop_from(world, item, Some(HeldBy { onto, release }), pos, velocity, None)
}

/// The dropped item's place until `RemoveFromContainer`: the owner `GetEntityForParenting` finds there (`None`: it takes
/// the world entity, before the parent item's held one), and whether its held entity has an owner or a parent to lose.
#[derive(Clone, Copy)]
struct HeldBy {
    onto: Option<Entity>,
    release: bool,
}

/// Item.RemoveFromContainer of the item `e` holds: OnParentChanged's held entity, then its associated entity.
fn remove_from_container(world: &mut World, e: Entity, mut item: Item, release: bool) -> Item {
    item.position = 0;
    if release {
        super::held_parent::release_held(world, &mut item);
    }
    super::associated::update_parent(world, &item, Some(e));
    if let Some(mut w) = world.get_mut::<WorldItem>(e) {
        w.0 = item.clone();
    }
    super::net_cache::invalidate(world, e);
    item
}

fn drop_from(
    world: &mut World,
    item: Item,
    held: Option<HeldBy>,
    pos: Vec3,
    velocity: rsf_physics::Vec3,
    rotation: Option<rsf_physics::Quat>,
) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(GENERIC_WORLD_PREFAB)?;
    let id = world.resource_mut::<NetIds>().take();
    let net = Networkable {
        id,
        prefab_id: prefab,
        group: None,
        creation_frame: world.resource::<SimTime>().frame,
    };
    let stored = drop_rotation(world, &item, velocity).or(rotation).map(super::bounds::StoredRotation::new);
    let tf = Transform {
        position: pos,
        rotation: stored.map_or(Vec3::ZERO, |s| s.euler),
    };
    let e = world.spawn((net, tf, WorldItem::created(item.clone()))).id();
    if let Some(s) = stored {
        world.entity_mut(e).insert(s);
    }
    world.resource_mut::<NetIndex>().0.insert(id, e);
    // WorldItem.InitializeItem's NpcFoodManager.Add, before Spawn
    crate::animal::brain::food::server_init(world, e);
    initialize_invokes(world, e);
    let group = super::regroup::grid_group(world, e);
    switch_group(world, e, group);
    // Spawn's SendNetworkUpdateImmediate; the group enter's queued update follows.
    super::network::send_network_update_immediate(world, e);
    set_world_entity(world, e);
    // SetWorldEntity → OnMovedToWorld: GetEntityForParenting is still the holder.
    super::associated::update_parent(world, &item, Some(held.and_then(|h| h.onto).unwrap_or(e)));
    crate::persist::held_saving::restore(world, &item);
    crate::item_physics::launch(world, e, velocity);
    let item = match held {
        Some(h) => remove_from_container(world, e, item, h.release),
        None => item,
    };
    crate::item::removes::follow_to_world(world, e);
    crate::plugins::world_hooks::item_dropped(world, e, &item);
    Some(e)
}

/// port: Item.Drop's `AlignWorldModelOnDrop` — `Euler(WorldModelDropOffset) × Euler(0,
/// LookRotation(velocity.normalized, up).eulerAngles.y, 0)`; `None`: Drop's own `rotation`
/// (`default(Quaternion)`, which the transform takes as identity).
#[crate::probe::hit]
fn drop_rotation(world: &World, item: &Item, velocity: rsf_physics::Vec3) -> Option<rsf_physics::Quat> {
    use crate::math::unity::{euler, euler_angles, look_rotation, mul, normalized_v};
    let offset = world.resource::<crate::truth::ItemDefinitions>().get(item.itemid)?.drop_align?;
    let yaw = euler_angles(look_rotation(normalized_v(velocity), rsf_physics::Vec3::UP)).y;
    Some(mul(euler(rsf_physics::v3(offset[0], offset[1], offset[2])), euler(rsf_physics::v3(0.0, yaw, 0.0))))
}

/// port: Item.DropAtRest — `Drop(pos, zero)`, then `DroppedItem.SettleOnGround`. `rest`: where a
/// recording's settled (the world model's collider bounds are not in the truth dump).
#[crate::probe::hit]
pub fn drop_at_rest(world: &mut World, item: Item, pos: Vec3, rest: Option<Vec3>) -> Option<Entity> {
    let e = drop(world, item, pos)?;
    settle_on_ground(world, e, rest);
    Some(e)
}

/// `SettleOnGround`'s `traceDistance` default.
const SETTLE_TRACE: f32 = 4.0;

/// port: DroppedItem.SettleOnGround — a ray from 0.5 m above down `0.5 + traceDistance`
/// (`item_physics::MASK`); on a hit the pivot goes the collider's bounds-bottom depth above it
/// (ours: the stand-in sphere's bottom, `world_model::item_sphere`), the body stops (`BecomeInactive`: kinematic, so no
/// position ticks) and `SendSettledPosition` sends the pose. No collider or no hit: it keeps falling.
#[crate::probe::hit]
fn settle_on_ground(world: &mut World, e: Entity, rest: Option<Vec3>) -> bool {
    let Some(from) = world.get::<Transform>(e).map(|t| t.position) else {
        return false;
    };
    let origin = rsf_physics::Vec3::from(from) + rsf_physics::v3(0.0, 0.5, 0.0);
    let down = rsf_physics::v3(0.0, -1.0, 0.0);
    let game = world.resource::<crate::physics::Physics>().game();
    let Some(hit) = game.trace(origin, down, 0.0, 0.5 + SETTLE_TRACE, crate::item_physics::MASK, None) else {
        return false;
    };
    let depth = match world.get::<WorldItem>(e) {
        Some(w) => crate::item_physics::world_model::item_sphere(world, w.0.itemid, w.0.amount).map(|(radius, offset)| radius - offset),
        None => Some(crate::item_physics::ITEM_RADIUS),
    };
    let Some(depth) = depth else {
        return false;
    };
    let at = rest.unwrap_or_else(|| Vec3::new(hit.point.x, hit.point.y + depth, hit.point.z));
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = at;
    }
    world.entity_mut(e).remove::<(crate::item_physics::ItemBody, crate::item_physics::net_position::PositionTick)>();
    // TODO(exact): a BecomeActive (its support gone) gives it no body back
    #[cfg(feature = "physx")]
    if world.get::<crate::item_physics::physx::PhysxBody>(e).is_some() {
        world.entity_mut(e).insert(crate::item_physics::physx::PhysxBody::Left);
    }
    super::net_cache::invalidate(world, e);
    let stamp = world.get_resource::<crate::item_physics::PhysicsClock>().map_or(0.0, |c| c.0);
    super::network::send_position_at(world, e, stamp);
    true
}

/// port: ItemPickup.Spawn — a spawned (not loaded) pickup creates its item (`itemDef`, `amount`,
/// `skinOverride`) and `InitializeItem`s it. `GetDespawnDuration` is infinite: no IdleDestroy.
#[crate::probe::hit]
pub fn spawn_pickup(world: &mut World, e: Entity) {
    if world.contains_resource::<crate::stability::LoadingSave>() || world.get::<WorldItem>(e).is_some() {
        return;
    }
    let Some(f) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.item_pickup.clone())
    else {
        return;
    };
    let Some(id) = world.resource::<crate::truth::ItemDefinitions>().by_name(&f.item).map(|d| d.itemid) else {
        return;
    };
    let Some(mut item) = crate::item_create::create(world, id, f.amount) else {
        return;
    };
    item.skin = f.skin;
    // Spawn's snapshot went out itemless; vanilla's next network tick carries one with the item.
    world.entity_mut(e).insert((WorldItem::new(item), super::NetworkDirty));
    // At startup the update can reach no one; our first frames run only once a player joins
    // (lockstep's run from its start frame, with the invoke in its list).
    if super::invoke_lockstep::on_handler(world) || world.query::<&super::player::Player>().iter(world).any(|p| p.owner.is_some()) {
        super::invoke_lockstep::send_item_update(world, e);
    }
}

/// `Item.Save` of a world item: `worldEntity` is its WorldItem once `Item.SetWorldEntity` set it. Only the disk gets what
/// is `inside` it.
fn saved(world: &World, e: Entity, inside: bool) -> Option<rsf_proto::generated::protobuf::Item> {
    let w = world.get::<WorldItem>(e)?;
    let mut item = save_item_with(&w.0, inside);
    if w.1 {
        item.world_entity = NetworkableId(world.get::<Networkable>(e)?.id.0);
    }
    Some(item)
}

/// `Item.MarkDirty` of a world item: `WorldItem.OnItemDirty`'s `InvalidateNetworkCache`, `DoItemNetworking`.
pub fn on_item_dirty(world: &mut World, e: Entity) {
    super::net_cache::invalidate(world, e);
    super::invoke_lockstep::send_item_update(world, e);
}

/// port: WorldItem.SendItemUpdate — ClientRPC `UpdateItem` {item} to the network group.
#[crate::probe::hit]
pub fn send_item_update(world: &mut World, e: Entity) {
    let Some(item) = saved(world, e, false) else {
        return;
    };
    let msg = UpdateItem {
        item: Some(Box::new(item)),
    };
    let name = world.resource::<StringPool>().get("UpdateItem");
    rpc_to_group(world, e, name, msg.to_bytes().unwrap_or_default());
}

/// Every entity's save passes here; only a `WorldItem` reaches the tagged [`save`].
pub fn save_world_item(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if world.get::<WorldItem>(e).is_some() {
        save(world, e, info, msg);
    } else {
        msg.world_item = None;
    }
}

/// port: WorldItem.Save — `worldItem.item`.
#[crate::probe::hit]
fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.world_item = saved(world, e, info.for_disk).map(|item| {
        Box::new(ProtoWorldItem {
            item: Some(Box::new(item)),
        })
    });
}
