//! High external walls and gates upgraded in place (`SimpleBuildingBlock` / `Door.DoSimpleUpgrade`): one item of the
//! prefab's `UpgradeItems` pays for it, `redirect_swap` puts that item's entity in the old one's place.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};

use super::block::Decay;
use super::errors::{self, show_toast};
use super::target::Placement;
use super::{BuildingDefs, Cx, blocked_by};
use crate::combat::hurt::seconds_since_attacked;
use crate::deployable::ctx;
use crate::entity::bounds;
use crate::rpc_surface::{Guard, guards};
use crate::truth::ItemDefinitions;

pub const DO_SIMPLE_UPGRADE: u32 = 2_824_056_853;
const COOLDOWN: f32 = 30.0;
const TRIGGER_LAYER: i32 = 0x2000_0000;

/// Whether `e`'s class has the RPC.
pub fn is_upgradable(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "SimpleBuildingBlock") || ctx::is(world, e, "Door")
}

pub fn do_simple_upgrade(world: &mut World, player: Entity, e: Entity, args: &[u8]) -> Result<(), NetError> {
    if ctx::is(world, e, "Door") { door_do_simple_upgrade(world, player, e, args) } else { block_do_simple_upgrade(world, player, e, args) }
}

/// port: Door.DoSimpleUpgrade
#[crate::probe::port(this = e, player = player, vector = super::upgrade_vector::do_simple_upgrade)]
fn door_do_simple_upgrade(world: &mut World, player: Entity, e: Entity, args: &[u8]) -> Result<(), NetError> {
    upgrade_by_index(world, player, e, args)
}

/// port: SimpleBuildingBlock.DoSimpleUpgrade
#[crate::probe::port(this = e, player = player, vector = super::upgrade_vector::do_simple_upgrade)]
fn block_do_simple_upgrade(world: &mut World, player: Entity, e: Entity, args: &[u8]) -> Result<(), NetError> {
    upgrade_by_index(world, player, e, args)
}

/// Both classes' RPC body: `Int32 index` into `UpgradeItems`.
fn upgrade_by_index(world: &mut World, player: Entity, e: Entity, args: &[u8]) -> Result<(), NetError> {
    const NAME: &str = "DoSimpleUpgrade";
    if !guards::test_named(world, player, e, NAME, Guard::CallsPerSecond(5)) || !guards::test_named(world, player, e, NAME, Guard::IsVisible(3.0)) {
        return Ok(());
    }
    let since = seconds_since_attacked(world, e);
    if since < COOLDOWN {
        let left = rsf_vectors::cs_format::fixed_single(COOLDOWN - since, 0);
        show_toast(world, player, errors::CANT_UPGRADE_RECENTLY_DAMAGED, &[left]);
        return Ok(());
    }
    let index = NetReader::new(args).i32()?;
    let item = usize::try_from(index).ok().and_then(|i| {
        let short = ctx::prefab(world, e)?.fields.base.upgrade_items.get(i)?;
        world.resource::<ItemDefinitions>().by_name(short).map(|d| d.itemid)
    });
    let Some(item) = item else { return Ok(()) };
    if !upgradable_can_upgrade(world, e, player, item) {
        tracing::debug!(target: "rsf_server::validate", "DoSimpleUpgrade rejected: CanUpgrade");
        return Ok(());
    }
    do_upgrade(world, e, player, item);
    Ok(())
}

/// `ISimpleUpgradable.CanUpgrade`.
fn upgradable_can_upgrade(world: &World, e: Entity, player: Entity, upgrade_item: i32) -> bool {
    if ctx::is(world, e, "Door") { door_can_upgrade(world, e, player, upgrade_item) } else { block_can_upgrade(world, e, player, upgrade_item) }
}

/// port: SimpleBuildingBlock.CanUpgrade
#[crate::probe::hit]
fn block_can_upgrade(world: &World, e: Entity, player: Entity, upgrade_item: i32) -> bool {
    can_upgrade(world, e, upgrade_item, player)
}

/// port: Door.CanUpgrade
#[crate::probe::hit]
fn door_can_upgrade(world: &World, e: Entity, player: Entity, upgrade_item: i32) -> bool {
    !crate::base::flags::has(world, e, crate::base::flags::OPEN) && can_upgrade(world, e, upgrade_item, player)
}

/// The construction the upgrade item deploys (`ItemModDeployable.entityPrefab`).
fn upgraded(world: &World, item: i32) -> Option<std::sync::Arc<super::defs::Construction>> {
    let defs = world.resource::<BuildingDefs>();
    defs.item_deployables.get(&item).and_then(|&p| defs.get(p))
}

/// port: SimpleUpgrade.CanUpgrade
#[crate::probe::port(ent = None, player = player)]
fn can_upgrade(world: &World, entity: Entity, upgrade_item: i32, player: Entity) -> bool {
    use crate::privilege::lookup::{entity_obb, is_building_blocked_at};
    crate::loot::pickup::can_interact(world, player)
        && !entity_obb(world, entity).is_some_and(|o| is_building_blocked_at(world, player, &o))
        && upgraded(world, upgrade_item).is_some()
        && !is_upgrade_blocked(world, entity, upgrade_item, player)
        && can_afford(world, upgrade_item, player)
}

/// port: SimpleUpgrade.IsUpgradeBlocked
#[crate::probe::port(ent = None, player = player)]
fn is_upgrade_blocked(world: &World, entity: Entity, upgrade_item: i32, player: Entity) -> bool {
    let Some(hit) = upgrade_block(world, entity, upgrade_item) else { return false };
    if let (Some(hit), Some(cx)) = (hit, Cx::new(world)) {
        tracing::debug!(target: "rsf_server::validate", "DoSimpleUpgrade: {:?} by {:?}", blocked_by::blocked_by_error(&cx, &hit), player);
    }
    true
}

/// What blocks the new prefab in the old pose: its deploy volumes (`DeployVolume.LastDeployHit`), or its male sockets'
/// mods (`Some(None)`).
pub(super) fn upgrade_block(world: &World, entity: Entity, upgrade_item: i32) -> Option<Option<super::volume::DeployHit>> {
    if ctx::is(world, entity, "DecorDeployable") || ctx::is(world, entity, "BaseLock") {
        return None;
    }
    let (Some(cx), Some(c), Some(pos)) = (Cx::new(world), upgraded(world, upgrade_item), bounds::position(world, entity)) else { return Some(None) };
    let rot = bounds::rotation_of(world, entity);
    let layer = world.get::<super::Placed>(entity).map_or(0, |p| p.construction.layer);
    if let Some(hit) = super::volume::check_hit(&cx, &c, pos, rot, !((1 << layer) | TRIGGER_LAYER), None) {
        return Some(Some(hit));
    }
    let mut place = Placement { position: pos, rotation: rot, is_populated: true, ignored_entity: Some(entity), ..Placement::none() };
    (0..c.sockets.len()).any(|i| c.sockets[i].male && !super::socket_mod::check_socket_mods(&cx, &c, i, &mut place)).then_some(None)
}

/// port: SimpleUpgrade.CanAffordUpgrade — `CostIsItem` is true for both classes.
/// TODO: `Creative.freeBuild` (no creative mode here).
#[crate::probe::port(ent = None, player = player)]
fn can_afford(world: &World, upgrade_item: i32, player: Entity) -> bool {
    super::pay::get_amount(world, player, upgrade_item) > 0
}

/// port: SimpleUpgrade.PayForUpgrade
#[crate::probe::port(ent = None, player = player)]
fn pay_for_upgrade(world: &mut World, upgrade_item: i32, player: Entity) {
    let taken = super::pay::take(world, player, upgrade_item, 1);
    crate::entity::rpc::raw_command(world, player, &format!("note.inv {upgrade_item} -1"));
    for i in &taken {
        super::pay::remove_item(world, i);
    }
}

/// port: SimpleUpgrade.DoUpgrade — which asks `CanUpgrade` a second time.
#[crate::probe::port(ent = None, player = player)]
fn do_upgrade(world: &mut World, entity: Entity, player: Entity, upgrade_item: i32) {
    if !upgradable_can_upgrade(world, entity, player, upgrade_item) {
        return;
    }
    let Some(c) = upgraded(world, upgrade_item) else { return };
    pay_for_upgrade(world, upgrade_item, player);
    let Some(new) = super::redirect_swap::do_redirect_swap(world, entity, c.prefab_id, 0) else { return };
    let userid = world.get::<crate::entity::player::Player>(player).map_or(0, |p| p.userid);
    crate::deployable::signs::access::set_owner(world, new, userid);
    // Gotcha: no place effect: `PrefabAttribute.PreProcess` removed the `Deployable` that `TryGetComponent` asks for.
    placed_now(world, new);
    super::manager::attach_to(world, new, None);
}

/// `timePlaced = GetNetworkTime()`.
pub(super) fn placed_now(world: &mut World, e: Entity) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    if let Some(mut d) = world.get_mut::<Decay>(e) {
        d.time_placed = now;
    }
}
