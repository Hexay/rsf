//! Base life (M5 W1): doors, code and key locks in entity slots, storage boxes' locks and
//! pickup, sleeping bags and respawning at them, ovens (campfire, furnace). Status, data and
//! what is not ported: docs/server/BASE.md.

pub mod bag;
pub mod bag_rpc;
pub mod code_lock;
pub mod cook;
pub mod defs;
pub mod deployer;
pub mod door;
pub mod door_model;
pub mod door_scenario;
pub mod firework;
pub mod flags;
pub mod heat;
pub mod key_lock;
pub mod lock;
pub mod locker;
pub mod mailbox;
pub mod oven;
pub mod oven_items;
pub mod oven_model;
pub mod oven_scenario;
pub mod pickup;
pub mod respawn;
pub mod slots;
pub mod storage;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::net::ConnId;

/// Client RPCs on base-life entities; `false` when none of them takes it. A short read is the
/// caller's "RPC Error in <name>" kick.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if msg.name_id == deployer::DO_DEPLOY {
        return deployer::on_rpc(world, player, target, &msg.args)
            .map_err(|_| RpcError::InHandler("DoDeploy"));
    }
    if door::on_rpc(world, player, target, msg.name_id) {
        return Ok(true);
    }
    if msg.name_id == locker::RPC_EQUIP && locker::is_locker(world, target) {
        locker::rpc_equip(world, player, target, &msg.args).map_err(|_| RpcError::InHandler("RPC_Equip"))?;
        return Ok(true);
    }
    if lock::on_rpc(world, player, target, msg).map_err(RpcError::InHandler)? {
        return Ok(true);
    }
    if world.get::<bag::Bag>(target).is_some()
        && let Some(name) = bag_rpc::rpc_name(msg.name_id)
    {
        if !crate::entity::guards::is_visible(world, target, player, 3.0) {
            tracing::debug!(target: "rsf_server::validate", "{name}: IsVisible(3)");
            return Ok(true);
        }
        bag_rpc::on_rpc(world, player, target, msg.name_id, &msg.args)
            .map_err(|_| RpcError::InHandler(name))?;
        return Ok(true);
    }
    if msg.name_id == oven::SV_SWITCH && world.get::<oven::Oven>(target).is_some() {
        if !crate::entity::guards::max_distance(world, target, player, 3.0) {
            return Ok(true);
        }
        let on = rsf_net::NetReader::new(&msg.args)
            .bool()
            .map_err(|_| RpcError::InHandler("SVSwitch"))?;
        oven::sv_switch(world, player, target, on);
        return Ok(true);
    }
    if msg.name_id == pickup::RPC_PICKUP_START {
        return Ok(pickup::on_rpc(world, player, target));
    }
    if is_bear_trap(world, target) && msg.name_id == world.resource::<crate::truth::StringPool>().get("RPC_Arm") {
        if crate::entity::guards::max_distance(world, target, player, 3.0) {
            flags::set(world, target, flags::ON, true);
        }
        return Ok(true);
    }
    Ok(false)
}

fn is_bear_trap(world: &World, e: Entity) -> bool {
    world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("BearTrap"))
}

/// `ServerInit` of doors, ovens and bags (placed or restored). Called by `lifecycle::server_init`.
pub fn server_init(world: &mut World, e: Entity) {
    door_model::server_init(world, e);
    let restored = world.get_resource::<crate::stability::LoadingSave>().is_some();
    lock::server_init(world, e);
    // port: BearTrap.ServerInit → Arm (RadialResetCorpses not ported; nothing fires it yet).
    if is_bear_trap(world, e) {
        flags::set(world, e, flags::ON, true);
    }
    mailbox::server_init(world, e);
    heat::attach(world, e);
    oven::server_init(world, e, restored);
    bag::server_init(world, e);
}

/// `OnPlaced` of a construction the planner spawns (before its `ServerInit`).
pub fn on_placed(world: &mut World, e: Entity, player: Entity) {
    bag::on_placed(world, e, player);
}

/// `OnFlagsChanged` of base-life entities.
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    door_model::on_flags_changed(world, e, old, new);
    heat::sync(world, e);
    crate::entity::cast_noclip::on_flags_changed(world, e);
    crate::vehicle::vine::on_flags_changed(world, e, new);
}

/// Per frame (Inbound): door animations, code-lock lockouts, the oven cook queue, fireworks.
pub fn frame(world: &mut World) {
    door_model::tick(world);
    code_lock::tick(world);
    cook::tick(world);
    firework::tick(world);
}

/// Startup: blueprints the dump lacks (the door key's) join the craftable ones.
pub fn install(world: &mut World) {
    let bps = world
        .get_resource::<crate::building::BuildingDefs>()
        .map(|d| d.extra.blueprints.clone())
        .unwrap_or_default();
    let mut all = world.resource_mut::<crate::truth::blueprints::Blueprints>();
    for bp in bps {
        all.insert(bp);
    }
}

/// The base-life part of `Save` (network): slots and parent, flags of locks, code locks, key
/// locks' owner info, bags, ovens.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    slots::save(world, e, msg);
    door_model::save(world, e, msg);
    mailbox::save(world, e, msg);
    if world.get::<slots::Child>(e).is_some()
        && let Some(b) = msg.base_entity.as_mut()
    {
        b.pos = Default::default();
        b.rot = Default::default();
    }
    if let Some(f) = world.get::<flags::BaseFlags>(e)
        && let Some(b) = msg.base_entity.as_mut()
    {
        b.flags = f.0;
        b.skinid = world.get::<lock::LockState>(e).map_or(0, |s| s.skin);
    }
    code_lock::save(world, e, info.for_connection, msg);
    key_lock::save(world, e, info.for_connection, msg);
    bag::save(world, e, info, msg);
    if world.get::<oven::Oven>(e).is_some() {
        oven::save(world, e, info.for_disk, msg);
    }
}

/// The userid of a viewing connection's player (0 when none).
pub fn viewer_userid(world: &World, conn: ConnId) -> u64 {
    world
        .resource::<crate::entity::groups::SubscriberIndex>()
        .0
        .get(&conn)
        .and_then(|&p| world.get::<crate::entity::player::Player>(p))
        .map_or(0, |p| p.userid)
}

/// port: BasePlayer.ShowToast(style, phrase, overlay: false).
#[crate::probe::hit]
pub fn toast(world: &mut World, player: Entity, style: i32, phrase: (&str, &str)) {
    toast_args(world, player, style, phrase, &[]);
}

/// [`toast`] with the phrase's arguments.
pub fn toast_args(world: &mut World, player: Entity, style: i32, phrase: (&str, &str), args: &[String]) {
    let mut a = vec![
        style.to_string(),
        phrase.0.to_owned(),
        phrase.1.to_owned(),
        "False".to_owned(),
    ];
    a.extend(args.iter().cloned());
    crate::entity::rpc::command(world, player, "gametip.showtoast_translated", &a);
}
