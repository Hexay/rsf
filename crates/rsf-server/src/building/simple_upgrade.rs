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

/// port: SimpleBuildingBlock.DoSimpleUpgrade
/// port: Door.DoSimpleUpgrade — `Int32 index`; `Door.CanUpgrade` also refuses an open one.
#[crate::probe::hit]
pub fn do_simple_upgrade(world: &mut World, player: Entity, e: Entity, args: &[u8]) -> Result<(), NetError> {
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
    let open = ctx::is(world, e, "Door") && crate::base::flags::has(world, e, crate::base::flags::OPEN);
    if open || !can_upgrade(world, e, item, player) {
        tracing::debug!(target: "rsf_server::validate", "DoSimpleUpgrade rejected: open {open} or CanUpgrade");
        return Ok(());
    }
    do_upgrade(world, e, player, item);
    Ok(())
}

/// The construction the upgrade item deploys (`ItemModDeployable.entityPrefab`).
fn upgraded(world: &World, item: i32) -> Option<std::sync::Arc<super::defs::Construction>> {
    let defs = world.resource::<BuildingDefs>();
    defs.item_deployables.get(&item).and_then(|&p| defs.get(p))
}

/// port: SimpleUpgrade.CanUpgrade
#[crate::probe::hit]
fn can_upgrade(world: &World, e: Entity, item: i32, player: Entity) -> bool {
    use crate::privilege::lookup::{entity_obb, is_building_blocked_at};
    crate::loot::pickup::can_interact(world, player)
        && !entity_obb(world, e).is_some_and(|o| is_building_blocked_at(world, player, &o))
        && upgraded(world, item).is_some()
        && !is_upgrade_blocked(world, e, item, player)
        && can_afford(world, item, player)
}

/// port: SimpleUpgrade.IsUpgradeBlocked — the new prefab's deploy volumes and male sockets' mods in the old pose.
/// TODO: the DecorDeployable and BaseLock exits, for the spray can's redirects (no caller here).
#[crate::probe::hit]
fn is_upgrade_blocked(world: &World, e: Entity, item: i32, player: Entity) -> bool {
    let (Some(cx), Some(c), Some(pos)) = (Cx::new(world), upgraded(world, item), bounds::position(world, e)) else { return true };
    let rot = bounds::rotation_of(world, e);
    let layer = world.get::<super::Placed>(e).map_or(0, |p| p.construction.layer);
    if let Some(hit) = super::volume::check_hit(&cx, &c, pos, rot, !((1 << layer) | TRIGGER_LAYER), None) {
        tracing::debug!(target: "rsf_server::validate", "DoSimpleUpgrade: {:?} by {:?}", blocked_by::blocked_by_error(&cx, &hit), player);
        return true;
    }
    let mut place = Placement { position: pos, rotation: rot, is_populated: true, ignored_entity: Some(e), ..Placement::none() };
    (0..c.sockets.len()).any(|i| c.sockets[i].male && !super::socket_mod::check_socket_mods(&cx, &c, i, &mut place))
}

/// port: SimpleUpgrade.CanAffordUpgrade — `CostIsItem` is true for both classes.
/// TODO: `Creative.freeBuild` (no creative mode here).
#[crate::probe::hit]
fn can_afford(world: &World, item: i32, player: Entity) -> bool {
    super::pay::get_amount(world, player, item) > 0
}

/// port: SimpleUpgrade.PayForUpgrade
#[crate::probe::hit]
fn pay_for_upgrade(world: &mut World, item: i32, player: Entity) {
    let taken = super::pay::take(world, player, item, 1);
    crate::entity::rpc::raw_command(world, player, &format!("note.inv {item} -1"));
    for i in &taken {
        super::pay::remove_item(world, i);
    }
}

/// port: SimpleUpgrade.DoUpgrade — which asks `CanUpgrade` a second time.
#[crate::probe::hit]
fn do_upgrade(world: &mut World, e: Entity, player: Entity, item: i32) {
    if !can_upgrade(world, e, item, player) {
        return;
    }
    let Some(c) = upgraded(world, item) else { return };
    pay_for_upgrade(world, item, player);
    let Some(new) = super::redirect_swap::do_redirect_swap(world, e, c.prefab_id, 0) else { return };
    let userid = world.get::<crate::entity::player::Player>(player).map_or(0, |p| p.userid);
    crate::deployable::signs::access::set_owner(world, new, userid);
    if let (Some(fx), Some(pos)) = (c.deployable.as_ref().and_then(|d| d.place_effect.clone()), bounds::position(world, new)) {
        crate::combat::effects::run_at(world, &fx, pos, rsf_physics::v3(0.0, 1.0, 0.0), 0);
    }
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
