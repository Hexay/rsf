//! The hammer on a `BuildingBlock`: `DoUpgradeToGrade` (grade + skin, paid) and `DoRotation`.
//! Both refuse a building-blocked player (`crate::privilege`). Status: docs/server/BUILDING.md.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_plugins::Hook;

use super::block::{Block, Placed, ROTATE_SECONDS, flags};
use super::defs::{BuildingDefs, ConstructionGrade, Cost, grade};
use super::errors::{self, show_toast};
use super::pay::{Toast, has_amounts, pay_costs};
use crate::combat::hurt::{seconds_since_attacked, set_health};
use crate::config::ServerConfig;
use crate::entity::{NetworkDirty, Transform};
use crate::sim::SimTime;

pub const DO_UPGRADE_TO_GRADE: u32 = 3_746_288_057;
pub const DO_ROTATION: u32 = 1_956_645_865;

/// `RPC_Server.MaxDistance(3f)` and `CanInteract`, the conditions every hammer RPC opens with.
pub(super) fn may_use(world: &mut World, player: Entity, block: Entity, rpc: &'static str) -> bool {
    let ok = crate::rpc_surface::guards::test_named(world, player, block, rpc, crate::rpc_surface::Guard::distance(3.0))
        && crate::loot::pickup::can_interact(world, player);
    if !ok {
        tracing::debug!(target: "rsf_server::validate", "{rpc} rejected: MaxDistance(3)/CanInteract");
    }
    ok
}

fn reject(why: &str) -> Result<(), NetError> {
    tracing::debug!(target: "rsf_server::validate", "DoUpgradeToGrade rejected: {why}");
    Ok(())
}

/// port: BuildingBlock.DoUpgradeToGrade — `Int32 grade, UInt64 skin` (a short read is the
/// caller's "RPC Error in DoUpgradeToGrade" kick).
#[crate::probe::hit]
pub fn do_upgrade_to_grade(
    world: &mut World,
    player: Entity,
    block: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    if !may_use(world, player, block, "DoUpgradeToGrade") {
        return Ok(());
    }
    let mut r = NetReader::new(args);
    let (target, skin) = (r.i32()?, r.u64()?);
    let (Some(p), Some(b)) = (
        world.get::<Placed>(block).map(|p| p.construction.clone()),
        world.get::<Block>(block).copied(),
    ) else {
        return Ok(());
    };
    let Some(g) = p.grade(target, skin).cloned() else {
        return Ok(());
    };
    // `GetGrade` falls back to the default grade: its asset decides, not the request.
    let (to, to_skin) = asset_of(world, &g);
    let can_change = crate::plugins::interact_hooks::grade_check(world, Hook::CanChangeGrade, player, block, to, to_skin)
        .unwrap_or_else(|| can_change_to_grade(world, player, block, &b, to, to_skin));
    if !can_change {
        // TODO: DeployVolume.LastDeployHit's BlockedByPlayer toast (teams are not ported).
        return reject("CanChangeToGrade");
    }
    if crate::plugins::action_hooks::structure_upgrade(world, block, player, to, to_skin) {
        return Ok(());
    }
    let cfg = world.resource::<ServerConfig>().decay.clone();
    let cost =
        world
            .resource::<BuildingDefs>()
            .cost_to_build(&p, &g, b.grade, cfg.cost_multiplier(to));
    let afford = crate::plugins::interact_hooks::grade_check(world, Hook::CanAffordUpgrade, player, block, to, to_skin)
        .unwrap_or_else(|| has_amounts(world, player, &cost));
    if !cfg.can_upgrade_to(to) || !afford {
        return reject("CanAffordUpgrade");
    }
    let since = seconds_since_attacked(world, block);
    if since < 30.0 {
        let left = rsf_vectors::cs_format::fixed_single(30.0 - since, 0);
        show_toast(
            world,
            player,
            errors::CANT_UPGRADE_RECENTLY_DAMAGED,
            &[left],
        );
        return reject("recently damaged");
    }
    let always_unlock = world
        .resource::<BuildingDefs>()
        .grade_asset(&g.asset)
        .is_some_and(|a| a.always_unlock);
    if !always_unlock && to_skin != 0 {
        // No Steam inventory: a skinned grade is never owned.
        show_toast(world, player, errors::SKIN_NOT_OWNED, &[]);
        return reject("skin not owned");
    }
    pay_for_upgrade(world, player, &cost);
    upgrade_effect(world, block, to, to_skin);
    change_grade_and_skin(world, block, to, to_skin);
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut d) = world.get_mut::<super::block::Decay>(block) {
        d.time_placed = now;
    }
    Ok(())
}

/// `constructionGrade.gradeBase.type` / `.skin`.
fn asset_of(world: &World, g: &ConstructionGrade) -> (i32, u64) {
    world
        .resource::<BuildingDefs>()
        .grade_asset(&g.asset)
        .map_or((g.grade, g.skin), |a| (a.grade, a.skin))
}

/// port: BuildingBlock.CanChangeToGrade — `HasUpgradePrivilege` (not lower, not the same grade
/// and skin, a real grade, not building-blocked) and not `IsUpgradeBlocked`.
#[crate::probe::hit]
fn can_change_to_grade(
    world: &World,
    player: Entity,
    block: Entity,
    b: &Block,
    to: i32,
    skin: u64,
) -> bool {
    let skin_id = world.get::<Placed>(block).map_or(0, |p| p.skin);
    if to < b.grade || (to == b.grade && skin == skin_id) || to <= grade::NONE || to >= grade::COUNT
    {
        return false;
    }
    !is_building_blocked(world, player, block)
        && !is_volume_blocked(world, block, |c| c.check_volume_on_upgrade)
}

/// `player.IsBuildingBlocked(transform.position, transform.rotation, bounds)` at the block.
fn is_building_blocked(world: &World, player: Entity, block: Entity) -> bool {
    crate::privilege::lookup::entity_obb(world, block)
        .is_some_and(|o| crate::privilege::lookup::is_building_blocked_at(world, player, &o))
}

/// port: BuildingBlock.IsUpgradeBlocked — `DeployVolume.Check` at the
/// block's pose against every layer but its own.
/// port: BuildingBlock.IsRotationBlocked
#[crate::probe::hit]
fn is_volume_blocked(
    world: &World,
    block: Entity,
    enabled: impl Fn(&super::Construction) -> bool,
) -> bool {
    let (Some(p), Some(tf), Some(cx)) = (
        world.get::<Placed>(block),
        world.get::<Transform>(block),
        super::Cx::new(world),
    ) else {
        return false;
    };
    let c = &p.construction;
    if !enabled(c) {
        return false;
    }
    let q = crate::entity::bounds::rotation_of(world, block);
    super::volume::check(&cx, c, tf.position.into(), q, !(1 << c.layer), None)
}

/// port: BuildingBlock.PayForUpgrade — each cost taken with `note.inv itemid -amount` (one
/// concatenated command string, not quoted arguments).
#[crate::probe::hit]
fn pay_for_upgrade(world: &mut World, player: Entity, cost: &[Cost]) {
    pay_costs(world, player, cost, Toast::Concatenated);
}

/// `ClientRPC(NetworkGroup, "DoUpgradeEffect", int grade, ulong skin)`.
fn upgrade_effect(world: &mut World, block: Entity, to: i32, skin: u64) {
    let name = world
        .resource::<crate::truth::StringPool>()
        .get("DoUpgradeEffect");
    let mut args = to.to_le_bytes().to_vec();
    args.extend(skin.to_le_bytes());
    crate::entity::rpc::rpc_to_group(world, block, name, args);
}

/// port: BuildingBlock.ChangeGradeAndSkin → OnSkinChanged + ChangeGrade: `SetGrade`; on a new
/// grade `SetHealthToMax` and `StartBeingRotatable`; `UpdateSkin` (the grade's colliders);
/// `SendNetworkUpdate`; `ResetUpkeepTime`; `UpdateSurroundingEntities`; the building's `Dirty`.
/// No navmesh or global network.
#[crate::probe::port(this = block)]
pub fn change_grade_and_skin(world: &mut World, block: Entity, to: i32, skin: u64) {
    let Some(before) = world.get::<Block>(block).copied() else {
        return;
    };
    if let Some(mut p) = world.get_mut::<Placed>(block) {
        p.skin = skin;
    }
    if let Some(mut b) = world.get_mut::<Block>(block) {
        b.skin = skin;
    }
    super::block_port::set_grade(world, block, to);
    let to = world.get::<Block>(block).map_or(to, |b| b.grade);
    if to != before.grade {
        let max = world
            .get::<Placed>(block)
            .and_then(|p| p.construction.grade(to, skin).map(|g| g.max_health));
        if let Some(max) = max {
            set_health(world, block, max);
        }
        start_being_rotatable(world, block);
    }
    super::skin::update_skin(world, block, false);
    world.entity_mut(block).insert(NetworkDirty);
    crate::privilege::decay::reset_upkeep_time(world, block);
    if world.get::<crate::stability::Stability>(block).is_some() {
        crate::stability::update_surrounding_entities(world, block);
    }
    let building = crate::privilege::lookup::building_id(world, block);
    crate::privilege::cupboard::building_dirty(world, building);
}

/// port: BuildingBlock.StartBeingRotatable — `Reserved1` on, `StopBeingRotatable` in 600 s.
#[crate::probe::hit]
fn start_being_rotatable(world: &mut World, block: Entity) {
    let now = world.resource::<SimTime>().seconds();
    let Some(mut p) = world.get_mut::<Placed>(block) else {
        return;
    };
    if p.construction.grades.is_empty() || !p.construction.can_rotate_after_placement {
        return;
    }
    p.stop_rotatable_at = Some(now + ROTATE_SECONDS);
    crate::base::flags::set(world, block, flags::CAN_ROTATE, true);
    super::block::invoke_stops(world, block);
}

/// port: BuildingBlock.DoRotation — `CanRotate` (rotatable after placement, `Reserved1` held,
/// not building-blocked, no `IsRotationBlocked` volume hit; no timed explosives exist):
/// `localRotation *= Euler(rotationAmount)`, links refreshed, surroundings re-checked, the skin
/// rebuilt, `SendNetworkUpdateImmediate`, `RefreshSkin` to the group.
#[crate::probe::port(this = block)]
pub fn do_rotation(world: &mut World, player: Entity, block: Entity) {
    if !may_use(world, player, block, "DoRotation") {
        return;
    }
    let Some(c) = world.get::<Placed>(block).map(|p| p.construction.clone()) else {
        return;
    };
    let flagged = world
        .get::<Placed>(block)
        .is_some_and(|p| p.flags & flags::CAN_ROTATE != 0);
    if c.grades.is_empty() || !c.can_rotate_after_placement || !flagged {
        tracing::debug!(target: "rsf_server::validate", "DoRotation rejected: not rotatable");
        return;
    }
    // port: BuildingBlock.HasRotationPrivilege
    if is_building_blocked(world, player, block) {
        tracing::debug!(target: "rsf_server::validate", "DoRotation rejected: building blocked");
        return;
    }
    if is_volume_blocked(world, block, |c| c.check_volume_on_rotate) {
        tracing::debug!(target: "rsf_server::validate", "DoRotation rejected: volume blocked");
        return;
    }
    if crate::plugins::world_hooks::structure_rotate(world, block, player) {
        return;
    }
    let q =crate::entity::bounds::rotation_of(world, block);
    let turned = super::geom::mul(q, super::geom::euler(c.rotation_amount));
    if let Some(mut tf) = world.get_mut::<Transform>(block) {
        tf.rotation = super::geom::euler_angles(turned).into();
    }
    crate::stability::refresh_entity_links(world, block, None);
    if world.get::<crate::stability::Stability>(block).is_some() {
        crate::stability::update_surrounding_entities(world, block);
    }
    super::skin::update_skin(world, block, true);
    super::skin::refresh_neighbours(world, block, false);
    crate::entity::network::send_network_update_immediate(world, block);
    let name = world
        .resource::<crate::truth::StringPool>()
        .get("RefreshSkin");
    crate::entity::rpc::rpc_to_group(world, block, name, Vec::new());
}
