//! `Deployer.DoDeploy` (guard `IsActiveItem`): a held slot item (lock, storage monitor) deployed
//! into a door's, box's or cupboard's slot (`DoDeploy_Slot`). `DoDeploy_Regular` has no subject (every in-scope
//! deployer item goes to a slot): only its no-permission toast is ported.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};

use super::defs::SlotDeployable;
use super::lock::{Kind, LockState};
use super::slots::{self, Child};
use super::{code_lock::Code, flags::BaseFlags, key_lock};
use crate::building::BuildingDefs;
use crate::building::errors::{NO_PERMISSION, TOO_FAR_AWAY, show_toast};
use crate::entity::bounds::{WorldTransform, distance, position, world_bounds};
use crate::entity::groups::switch_group;
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetIndex, NetworkDirty, Networkable, Transform, network};
use crate::truth::{Prefabs, StringPool};

pub const DO_DEPLOY: u32 = 3_001_117_906;

/// `true` when `held` is a `Deployer` (the RPC is its own); a short read kicks "RPC Error in
/// DoDeploy".
pub fn on_rpc(world: &mut World, player: Entity, held: Entity, args: &[u8]) -> NetResult<bool> {
    let is_deployer = world
        .get::<Networkable>(held)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("Deployer"));
    if !is_deployer {
        return Ok(false);
    }
    if !crate::melee::is_active_item(world, player, held) {
        tracing::debug!(target: "rsf_server::validate", "DoDeploy: IsActiveItem failed");
        return Ok(true);
    }
    do_deploy(world, player, held, args)?;
    Ok(true)
}

/// The owner item's `ItemModDeployable.entityPrefab` and its uid.
fn deploy_target(world: &World, held: Entity) -> Option<(u64, u32)> {
    let uid = world.get::<Held>(held)?.item_uid;
    let player = owner_player(world, held)?;
    let item = world.get::<PlayerInventory>(player)?.containers.item(uid)?;
    let prefab = *world
        .resource::<BuildingDefs>()
        .item_deployables
        .get(&item.itemid)?;
    Some((uid, prefab))
}

/// The prefab's `Deployable`: extra.json's few, else prefabattributes.json's.
fn deployable(world: &World, prefab: u32) -> Option<SlotDeployable> {
    let prefabs = world.resource::<Prefabs>();
    let path = prefabs.get(prefab)?.path.to_ascii_lowercase();
    if let Some(d) = world.resource::<BuildingDefs>().extra.deployables.get(&path) {
        return Some(d.clone());
    }
    let f = &prefabs.attributes.find_first(prefab, "Deployable")?.fields;
    Some(SlotDeployable {
        to_slot: f["toSlot"].as_bool()?,
        slot: slots::by_name(f["slot"].as_str()?)?,
        place_effect: f["placeEffect"].as_str().filter(|s| !s.is_empty()).map(str::to_owned),
    })
}

/// port: Deployer.DoDeploy — `CanInteract`; the deployable (`GetDeployable`); `Ray`, `EntityID`.
#[crate::probe::hit]
fn do_deploy(world: &mut World, player: Entity, held: Entity, args: &[u8]) -> NetResult<()> {
    if !crate::loot::pickup::can_interact(world, player) {
        tracing::debug!(target: "rsf_server::validate", "DoDeploy: CanInteract failed");
        return Ok(());
    }
    let Some((uid, prefab)) = deploy_target(world, held) else {
        tracing::debug!(target: "rsf_server::validate", "DoDeploy: held item has no deployable");
        return Ok(());
    };
    let Some(dep) = deployable(world, prefab) else {
        tracing::debug!(target: "rsf_server::validate", "DoDeploy: no Deployable on prefab {prefab}");
        return Ok(());
    };
    let mut r = NetReader::new(args);
    let (_origin, _dir) = (r.vector3()?, r.vector3()?);
    let target = r.u64()?;
    if crate::plugins::interact_hooks::with_value(world, rsf_plugins::Hook::CanDeployItem, player, held, 0, target) {
        return Ok(());
    }
    if dep.to_slot {
        let fx = dep.place_effect.as_deref();
        deploy_slot(world, (player, held), uid, prefab, dep.slot, fx, target);
    } else {
        deploy_regular(world, player, uid);
    }
    Ok(())
}

/// port: Deployer.DoDeploy_Regular — only its `CanBuild` refusal. TODO: the placement (no
/// in-scope deployer item lands here yet).
#[crate::probe::hit]
fn deploy_regular(world: &mut World, player: Entity, uid: u64) {
    let has_item = world
        .get::<PlayerInventory>(player)
        .and_then(|i| i.containers.item(uid))
        .is_some_and(|i| i.amount > 0);
    if has_item && !crate::privilege::lookup::can_build(world, player) {
        show_toast(world, player, NO_PERMISSION, &[]);
    }
}

/// port: Deployer.DoDeploy_Slot — no tutorials or creative mode.
#[crate::probe::hit]
fn deploy_slot(
    world: &mut World,
    (player, held): (Entity, Entity),
    uid: u64,
    prefab: u32,
    slot: i32,
    place_effect: Option<&str>,
    target: u64,
) {
    let Some(item) = world
        .get::<PlayerInventory>(player)
        .and_then(|i| i.containers.item(uid))
        .cloned()
        .filter(|i| i.amount > 0)
    else {
        return;
    };
    let at_player = position(world, player).unwrap_or_default();
    if !crate::privilege::lookup::can_build(world, player)
        || crate::building::volume::build_blocked_by_monument(world, at_player)
    {
        return show_toast(world, player, NO_PERMISSION, &[]);
    }
    let Some(&parent) = world.resource::<NetIndex>().0.get(&crate::entity::NetId(target)) else {
        tracing::debug!(target: "rsf_server::validate", "DoDeploy: no entity {target}");
        return;
    };
    if !slots::has_slot(world, parent, slot) || slots::get_slot(world, parent, slot).is_some() {
        tracing::debug!(target: "rsf_server::validate", "DoDeploy: {target} has no free slot {slot}");
        return;
    }
    let at = position(world, parent).unwrap_or_default();
    if distance(world, player, at) > 3.0 {
        return show_toast(world, player, TOO_FAR_AWAY, &[]);
    }
    if let Some(obb) = world_bounds(world, parent)
        && !crate::privilege::lookup::can_build_at(world, player, &obb)
    {
        return show_toast(world, player, NO_PERMISSION, &[]);
    }
    let Some(child) = spawn_child(world, prefab, (parent, slot), item.skin, (player, held)) else {
        return;
    };
    if let Some(id) = world.get::<Networkable>(child).map(|n| n.id) {
        slots::set_slot(world, parent, slot, Some(id));
    }
    if let Some(fx) = place_effect {
        crate::combat::effects::run_at(world, fx, at, rsf_physics::Vec3::UP, 0);
    }
    crate::plugins::spawn_hooks::item_deployed(world, held, parent, child);
    use_item_amount(world, player, held, uid, item.amount);
}

/// port: HeldEntity.UseItemAmount(int,bool) (1) — the last unit: `Client_OnPreDestroyViaItemSpent` to the
/// held entity's group before the item goes (`DestroyThis`).
#[crate::probe::hit]
fn use_item_amount(world: &mut World, player: Entity, held: Entity, uid: u64, amount: i32) {
    if amount <= 1 {
        let id = world.resource::<StringPool>().get("Client_OnPreDestroyViaItemSpent");
        crate::entity::rpc::rpc_to_group(world, held, id, Vec::new());
    }
    crate::building::pay::use_item(world, player, uid);
}

/// `CreateEntity` + `SetParent(parent, anchor)` + `OwnerID` + `OnDeployed` + `Spawn`: the child
/// at the parent's pose (its anchor bone is not baked), in the parent's group.
fn spawn_child(
    world: &mut World,
    prefab: u32,
    (parent, slot): (Entity, i32),
    skin: u64,
    (player, held): (Entity, Entity),
) -> Option<Entity> {
    let tf = world.get::<Transform>(parent).copied()?;
    let parent_net = world.get::<Networkable>(parent).cloned()?;
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = crate::entity::spawn::create_prefab(world, prefab, tf.position, tf.rotation, one)?;
    let bone = world.resource::<StringPool>().get(slots::anchor_name(slot));
    world.entity_mut(e).insert((Child { parent: parent_net.id, bone }, WorldTransform));
    if let Some(g) = parent_net.group {
        switch_group(world, e, g);
    }
    let owner = super::lock::user(world, player);
    let (lock, is_key) = world
        .resource::<Prefabs>()
        .get(prefab)
        .map_or((false, false), |p| (p.is("BaseLock"), p.is("KeyLock")));
    if lock {
        let kind = if is_key { Kind::Key(Default::default()) } else { Kind::Code(Box::<Code>::default()) };
        world.entity_mut(e).insert((LockState { owner, skin, kind }, BaseFlags::default()));
    } else {
        crate::deployable::signs::access::set_owner(world, e, owner);
    }
    on_deployed(world, e, (player, held), is_key);
    crate::lifecycle::server_init(world, e);
    // Before Spawn, KeyLock.Lock's SendNetworkUpdate reaches nobody.
    world.entity_mut(e).remove::<NetworkDirty>();
    crate::children::spawn_with_first_update(world, e, |w| network::send_network_update_immediate(w, e));
    crate::entity::components_port::broadcast_on_parent_spawning(world, e);
    Some(e)
}

/// port: BaseEntity.OnDeployed (the slot types' overrides: KeyLock; BaseCombatEntity's item ownership)
#[crate::probe::hit]
fn on_deployed(world: &mut World, e: Entity, (player, held): (Entity, Entity), is_key: bool) {
    if is_key {
        key_lock::on_deployed(world, e, Some(player));
    }
    crate::entity::held::take_deployed_ownership(world, e, held);
}
