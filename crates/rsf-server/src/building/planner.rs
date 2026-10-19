//! `Planner.DoPlace`: the client's `CreateBuilding` → a `Construction.Target` → `DoBuild`.
//! Rejections toast the player as vanilla and log at debug under `rsf_server::validate`.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::CreateBuilding;

use super::defs::Construction;
use super::errors::{self, Phrase, show_toast};
use super::spawn::{Builder, spawn_construction};
use super::target::{Aim, Target, TargetEntity, to_world};
use super::{Cx, pay};
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3 as MVec3;
use crate::truth::{Prefabs, StringPool};

/// `DoPlace`'s RPC id.
pub const DO_PLACE: u32 = 1_872_774_636;

fn reject(world: &mut World, player: Entity, p: Phrase, why: &str) {
    tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: {why}");
    show_toast(world, player, p, &[]);
}

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> rsf_physics::Vec3 {
    MVec3::from_proto(p).into()
}

/// port: Planner.DoPlace — `IsActiveItem`, `CanInteract`, the proto (a read failure is the
/// caller's "RPC Error in DoPlace" kick), then `DoBuild`.
pub fn do_place(world: &mut World, player: Entity, planner: Entity, args: &[u8]) -> Result<(), NetError> {
    if !crate::melee::is_active_item(world, player, planner) {
        return Ok(());
    }
    if !crate::loot::pickup::can_interact(world, player) {
        return Ok(());
    }
    let msg = NetReader::new(args).proto::<CreateBuilding>(Limits::rpc())?;
    do_build_msg(world, planner, &msg);
    Ok(())
}

/// The planner's owner item: (uid, itemid, skin, condition fraction, instance data int).
fn owner_item(world: &World, player: Entity, planner: Entity) -> Option<(u64, i32, u64, Option<f32>, Option<i32>)> {
    let uid = world.get::<Held>(planner)?.item_uid;
    let item = world.get::<PlayerInventory>(player)?.containers.item(uid)?;
    Some((
        uid,
        item.itemid,
        item.skin,
        item.condition.map(|(c, m)| if m > 0.0 { c / m } else { 1.0 }),
        item.instance_data.as_ref().map(|d| d.data_int),
    ))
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
        is_door: world.resource::<Prefabs>().get(net.prefab_id).is_some_and(|p| p.is("Door")),
    })
}

/// port: Planner.DoBuild(CreateBuilding)
pub fn do_build_msg(world: &mut World, planner: Entity, msg: &CreateBuilding) {
    let Some(player) = owner_player(world, planner) else {
        return;
    };
    let Some(c) = world.get_resource::<super::BuildingDefs>().and_then(|d| d.get(msg.block_id)) else {
        return reject(world, player, errors::COULDNT_FIND_CONSTRUCTION, "no construction");
    };
    let Some((item_uid, itemid, item_skin, condition, instance_data)) = owner_item(world, player, planner) else {
        return;
    };
    let item_deploys = world.resource::<super::BuildingDefs>().item_deployables.get(&itemid).copied();
    let cost = c.default_grade().map(|g| g.cost.clone()).unwrap_or_default();
    if !pay::can_afford(world, player, &cost, item_deploys.is_some()) {
        tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: cannot afford");
        return pay::send_failed_resources(world, player, &cost);
    }
    let violated = world.get::<crate::entity::antihack::AntiHack>(player).is_some_and(|a| {
        world.resource::<crate::sim::SimTime>().seconds() - a.0.player.last_movement_violation_time < 1.0
    });
    if violated {
        let kind = world.get::<crate::entity::antihack::AntiHack>(player).map(|a| format!("{:?}", a.0.player.last_violation_type)).unwrap_or_default();
        tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: movement antihack");
        return show_toast(world, player, errors::ANTIHACK_WITH_REASON, &[kind]);
    }
    let construction_deploys = c.deployable.is_some().then_some(c.prefab_id);
    if item_deploys != construction_deploys {
        // TODO: GetUpgradeDeployable / DoUpgrade (tiered deployables placed onto their lower tier).
        return reject(world, player, errors::DEPLOYABLE_MISMATCH, "deployable mismatch");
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
        let Some(t) = world.resource::<NetIndex>().0.get(&NetId(msg.entity.0)).copied().and_then(|e| target_entity(world, e)) else {
            return reject(world, player, errors::COULDNT_FIND_ENTITY, "no target entity");
        };
        aim = to_world(aim, t.position, t.rotation, msg.is_snapped);
        if msg.socket != 0 {
            let name = world.resource::<StringPool>().name(msg.socket).to_owned();
            let found = (!name.is_empty())
                .then(|| t.construction.as_ref().and_then(|tc| tc.socket(&name).map(|i| (i, tc.sockets[i].clone()))))
                .flatten();
            let Some(s) = found else {
                return reject(world, player, errors::COULDNT_FIND_SOCKET, "no target socket");
            };
            socket = Some(s);
        } else if t.is_door {
            return reject(world, player, errors::CANT_DEPLOY_ON_DOOR, "door target");
        }
        entity = Some(t);
    }
    let supports_children = entity.as_ref().is_some_and(|t| t.construction.as_ref().is_some_and(|tc| tc.is_building_block));
    let should_parent = supports_children && c.deployable.as_ref().is_some_and(|d| d.set_socket_parent);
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
    if should_parent {
        let p = target.world_position().unwrap_or(target.position);
        let d = target.entity().map_or(f32::MAX, |e| crate::entity::bounds::distance(world, e, p));
        if d > 1.0 {
            return reject(world, player, errors::PARENT_TOO_FAR, "parent too far");
        }
    }
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let builder = Builder { player, userid, item_uid, item_skin, condition, instance_data };
    do_build(world, &mut target, &c, &builder, item_deploys.map(|_| item_uid));
}

/// port: Planner.DoBuild(Construction.Target, Construction)
fn do_build(world: &mut World, target: &mut Target, c: &Arc<Construction>, b: &Builder, deployable_item: Option<u64>) {
    let finite = |v: rsf_physics::Vec3| v.is_finite();
    if !finite(target.ray_origin) || !finite(target.ray_dir) || !finite(target.position) || !finite(target.normal) {
        return;
    }
    if let Some(e) = target.entity() {
        crate::stability::links::entity_links(world, e, true);
    }
    let player = b.player;
    if let Some((i, s)) = target.socket.clone() {
        if !s.female {
            return reject(world, player, errors::SOCKET_NOT_FEMALE, "socket not female");
        }
        if target.entity().is_some_and(|e| super::manager::is_occupied(world, e, i)) {
            return reject(world, player, errors::SOCKET_OCCUPIED, "socket occupied");
        }
        if target.on_terrain {
            tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: on terrain with a socket");
            return;
        }
    }
    let deploy_pos = target.world_position().unwrap_or(target.position);
    let placed = {
        let Some(cx) = Cx::new(world) else { return };
        // TODO: AntiHack.TestIsBuildingInsideSomething — IsInsideMesh needs back-face raycasts.
        if c.alternative_los.is_empty() && !super::los::has_line_of_sight(&cx, deploy_pos, target, c) {
            Err(Some(("error_lineofsightblocked".to_owned(), errors::LINE_OF_SIGHT_BLOCKED.1.to_owned())))
        } else {
            match super::placement::update_placement(&cx, c, target) {
                Some(pose) => Ok(pose),
                None => Err(cx.error.take().phrase),
            }
        }
    };
    let (pos, rot) = match placed {
        Ok(p) => p,
        Err(phrase) => {
            tracing::debug!(target: "rsf_server::validate", "DoPlace rejected: placement {phrase:?}");
            if let Some((t, e)) = phrase.filter(|(_, e)| !e.is_empty()) {
                show_toast(world, player, (&t, &e), &[]);
            }
            return;
        }
    };
    let attach = target.entity();
    let Some(e) = spawn_construction(world, c, pos, rot, b, attach) else {
        return;
    };
    // TODO: SetParent onto the target for setSocketParent deployables (no entity parenting yet).
    let (fx_pos, fx_normal) = match (target.entity.as_ref(), target.socket.as_ref()) {
        (Some(t), Some((_, s))) => (super::geom::trs_point(t.position, t.rotation, s.position), t.rotation.rotate(rsf_physics::v3(0.0, 1.0, 0.0))),
        _ => (target.position, target.normal),
    };
    if let Some(fx) = c.deployable.as_ref().and_then(|d| d.place_effect.clone()) {
        crate::combat::effects::run_at(world, &fx, fx_pos, fx_normal, 0);
    }
    pay::pay(world, player, &c.default_grade().map(|g| g.cost.clone()).unwrap_or_default(), deployable_item);
    tracing::debug!("DoPlace: {} {:?} at {pos:?}", c.path, world.get::<Networkable>(e).map(|n| n.id));
}
