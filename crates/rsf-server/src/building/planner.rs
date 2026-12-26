//! `Planner.DoPlace`: the client's `CreateBuilding` → a `Construction.Target` → `DoBuild`.
//! Rejections toast the player as vanilla and log at debug under `rsf_server::validate`.

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::CreateBuilding;

use super::errors::{self, Phrase, show_toast};
use super::pay;
use super::spawn::Builder;
use super::target::{Aim, Target, TargetEntity, to_world};
use super::wallpaper::place as paper;
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3 as MVec3;
use crate::truth::{Prefabs, StringPool};

/// `DoPlace`'s RPC id.
pub const DO_PLACE: u32 = 1_872_774_636;

pub(super) fn reject(world: &mut World, player: Entity, p: Phrase, why: &str) {
    tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: {why}");
    show_toast(world, player, p, &[]);
}

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> rsf_physics::Vec3 {
    MVec3::from_proto(p).into()
}

/// port: Planner.DoPlace — `IsActiveItem`, `CanInteract`, the proto (a read failure is the
/// caller's "RPC Error in DoPlace" kick), then `DoBuild`.
#[crate::probe::hit]
pub fn do_place(
    world: &mut World,
    player: Entity,
    planner: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    if !crate::melee::is_active_item(world, player, planner) {
        let inv = world.get::<PlayerInventory>(player);
        tracing::debug!(
            target: "rsf_server::validate",
            "DoPlace: not the active item (player {:?}, planner {:?} owner {:?}, active item {:?} held {:?})",
            world.get::<Networkable>(player).map(|n| n.id.0),
            world.get::<Networkable>(planner).map(|n| n.id.0),
            world.get::<Held>(planner).and_then(|h| h.owner).map(|o| o.0),
            inv.map(|i| i.active_item),
            inv.and_then(|i| i.active()).map(|i| i.held_entity),
        );
        return Ok(());
    }
    if !crate::loot::pickup::can_interact(world, player) {
        tracing::debug!(target: "rsf_server::validate", "DoPlace: cannot interact");
        return Ok(());
    }
    let msg = NetReader::new(args).game_proto::<CreateBuilding>(Limits::rpc())?;
    do_build_msg(world, planner, &msg);
    Ok(())
}

/// The planner's owner item.
pub(super) struct OwnerItem {
    pub(super) uid: u64,
    pub(super) itemid: i32,
    pub(super) skin: u64,
    /// `conditionNormalized` when it has a condition.
    pub(super) condition: Option<f32>,
    pub(super) instance_data: Option<i32>,
}

pub(super) fn owner_item(world: &World, player: Entity, planner: Entity) -> Option<OwnerItem> {
    let uid = world.get::<Held>(planner)?.item_uid;
    let item = world.get::<PlayerInventory>(player)?.containers.item(uid)?;
    Some(OwnerItem {
        uid,
        itemid: item.itemid,
        skin: item.skin,
        condition: item
            .condition
            .map(|(c, m)| if m > 0.0 { c / m } else { 1.0 }),
        instance_data: item.instance_data.as_ref().map(|d| d.data_int),
    })
}

/// The entity a `CreateBuilding` names: its pose and construction.
fn target_entity(world: &World, e: Entity) -> Option<TargetEntity> {
    let net = world.get::<Networkable>(e)?;
    let defs = world.resource::<super::BuildingDefs>();
    Some(TargetEntity {
        entity: e,
        position: world.get::<crate::entity::Transform>(e)?.position.into(),
        rotation: crate::entity::bounds::rotation_of(world, e),
        prefab_id: net.prefab_id,
        construction: defs.get(net.prefab_id),
        is_door: world
            .resource::<Prefabs>()
            .get(net.prefab_id)
            .is_some_and(|p| p.is("Door")),
    })
}

/// port: Planner.DoBuild(CreateBuilding)
#[crate::probe::hit]
pub fn do_build_msg(world: &mut World, planner: Entity, msg: &CreateBuilding) {
    let Some(player) = owner_player(world, planner) else {
        return;
    };
    let Some(c) = world
        .get_resource::<super::BuildingDefs>()
        .and_then(|d| d.get(msg.block_id))
    else {
        return reject(
            world,
            player,
            errors::COULDNT_FIND_CONSTRUCTION,
            "no construction",
        );
    };
    let Some(OwnerItem {
        uid: item_uid,
        itemid,
        skin: item_skin,
        condition,
        instance_data,
    }) = owner_item(world, player, planner)
    else {
        tracing::debug!(target: "rsf_server::validate", "DoPlace: the planner has no item");
        return;
    };
    let target = world.resource::<NetIndex>().0.get(&NetId(msg.entity.0)).copied().filter(|_| msg.entity.0 != 0);
    let papers = paper::is_planner(world, planner);
    let item_deploys = if papers {
        paper::deployable(world, target)
    } else {
        world.resource::<super::BuildingDefs>().item_deployables.get(&itemid).copied()
    };
    let cost = c.default_grade().map(|g| g.cost.clone()).unwrap_or_default();
    let hooked = match item_deploys {
        // WallpaperPlanner.CanAffordToPlace: true
        _ if papers => Some(true),
        None if world.get::<PlayerInventory>(player).is_some() => {
            crate::plugins::hooks::can_afford_to_place(world, planner, player, c.prefab_id)
        }
        _ => None,
    };
    if !hooked.unwrap_or_else(|| pay::can_afford(world, player, &cost, item_deploys.is_some())) {
        tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: cannot afford");
        return pay::send_failed_resources(world, player, &cost);
    }
    let violated = world
        .get::<crate::entity::antihack::AntiHack>(player)
        .is_some_and(|a| {
            crate::entity::antihack::clock(world) - a.state.player.last_movement_violation_time < 1.0
        });
    if violated {
        let kind = world
            .get::<crate::entity::antihack::AntiHack>(player)
            .map(|a| format!("{:?}", a.state.player.last_violation_type))
            .unwrap_or_default();
        tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: movement antihack");
        return show_toast(world, player, errors::ANTIHACK_WITH_REASON, &[kind]);
    }
    let construction_deploys = c.deployable.is_some().then_some(c.prefab_id);
    if item_deploys != construction_deploys {
        let tier = item_deploys.zip(target).and_then(|(i, t)| super::tier_upgrade::upgrade_deployable(world, i, t));
        if let Some(replaced) = target.filter(|_| construction_deploys.is_some() && tier == construction_deploys) {
            let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
            let builder = Builder { planner, player, userid, item_uid, item_skin, condition, instance_data };
            super::tier_upgrade::do_upgrade(world, &builder, replaced, &c);
            return;
        }
        return reject(
            world,
            player,
            errors::DEPLOYABLE_MISMATCH,
            "deployable mismatch",
        );
    }
    let mut aim = Aim {
        ray_origin: v(&msg.ray.origin),
        ray_dir: v(&msg.ray.direction),
        position: v(&msg.position),
        normal: v(&msg.normal),
        rotation: v(&msg.rotation),
        snapped_position: v(&msg.snapped_position),
        snapped_rotation: v(&msg.snapped_rotation),
    };
    let mut entity = None;
    let mut socket = None;
    if msg.entity.0 != 0 {
        let Some(t) = world
            .resource::<NetIndex>()
            .0
            .get(&NetId(msg.entity.0))
            .copied()
            .and_then(|e| target_entity(world, e))
        else {
            return reject(
                world,
                player,
                errors::COULDNT_FIND_ENTITY,
                "no target entity",
            );
        };
        aim = to_world(aim, t.position, t.rotation, msg.is_snapped);
        if msg.socket != 0 {
            let name = world.resource::<StringPool>().name(msg.socket).to_owned();
            let found = (!name.is_empty())
                .then(|| {
                    t.construction
                        .as_ref()
                        .and_then(|tc| tc.socket(&name).map(|i| (i, tc.sockets[i].clone())))
                })
                .flatten();
            let Some(s) = found else {
                return reject(
                    world,
                    player,
                    errors::COULDNT_FIND_SOCKET,
                    "no target socket",
                );
            };
            socket = Some(s);
        } else if t.is_door {
            return reject(world, player, errors::CANT_DEPLOY_ON_DOOR, "door target");
        }
        entity = Some(t);
    }
    let supports_children = entity.as_ref().is_some_and(|t| {
        t.construction
            .as_ref()
            .is_some_and(|tc| tc.is_building_block)
            || crate::farming::parent::supports_child_deployables(world, t.prefab_id)
    });
    let should_parent =
        supports_children && c.deployable.as_ref().is_some_and(|d| d.set_socket_parent);
    let mut target = Target {
        valid: true,
        ray_origin: aim.ray_origin,
        ray_dir: rsf_physics::math::unity::normalized_managed(aim.ray_dir),
        entity,
        socket,
        on_terrain: msg.onterrain,
        position: aim.position,
        normal: aim.normal,
        rotation: aim.rotation,
        player,
        building_blocked: false,
        is_holding_shift: msg.is_holding_shift,
        snapping_mode: msg.snapping_mode,
        is_snapped: msg.is_snapped,
        snapped_position: aim.snapped_position,
        snapped_rotation: aim.snapped_rotation,
        should_parent,
    };
    let at = [target.position.x, target.position.y, target.position.z];
    if crate::plugins::hooks::can_build(world, planner, player, c.prefab_id, target.entity(), at) {
        return;
    }
    if should_parent {
        let p = target.world_position().unwrap_or(target.position);
        let d = target
            .entity()
            .map_or(f32::MAX, |e| crate::entity::bounds::distance(world, e, p));
        if d > 1.0 {
            return reject(world, player, errors::PARENT_TOO_FAR, "parent too far");
        }
    }
    if !c.can_bypass_building_permission && !crate::privilege::lookup::can_build(world, player) {
        return reject(world, player, errors::NO_PERMISSION, "CanBuild");
    }
    if papers {
        return paper::do_build(world, planner, &target, &c, item_skin);
    }
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let builder = Builder { planner, player, userid, item_uid, item_skin, condition, instance_data };
    super::build::do_build(
        world,
        &mut target,
        &c,
        &builder,
        item_deploys.map(|_| item_uid),
    );
}
