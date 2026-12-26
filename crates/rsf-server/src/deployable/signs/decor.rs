//! Decor with a one-shot interaction: fish mounts, figurines, hunting trophies, easels, image
//! entities, freehand spray lines.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SkullTrophy};

use super::fields;
use crate::entity::save::SaveInfo;
use crate::loot::LootInventory;
use crate::base::flags::{BUSY, RESERVED1};
use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::Transform;
use crate::entity::rpc_server::RpcError;
use crate::truth::ItemDefinitions;

fn clear_busy_later(world: &mut World, e: Entity, t: super::Timer, delay: f32) {
    ctx::set(world, e, BUSY, true);
    ctx::invoke(world, e, crate::deployable::Timer::Signs(t), delay);
}

/// port: FishMount.ClearBusy — also DeployedFigurine.ClearBusy.
#[crate::probe::hit]
pub fn clear_busy(world: &mut World, e: Entity) {
    ctx::set(world, e, BUSY, false);
}

/// port: FishMount.get_GetCurrentFishItemIndex — `FishMountIndex` of slot 0's item, -1 without a fish.
#[crate::probe::hit]
pub fn fish_index(world: &World, e: Entity) -> i32 {
    let index = world.get::<LootInventory>(e).and_then(|LootInventory(inv)| {
        world.resource::<ItemDefinitions>().get(inv.items[inv.slot(0)?].itemid)?.fish_mount_index
    });
    index.unwrap_or(-1)
}

/// port: FishMount.OnItemAddedOrRemoved — `HasFish` (`Reserved1`) locally, SendNetworkUpdate; the index is read at the save.
#[crate::probe::hit]
pub fn on_fish_added_or_removed(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "FishMount") {
        return;
    }
    let fish = fish_index(world, e) >= 0;
    ctx::set_local(world, e, RESERVED1, fish);
    ctx::update(world, e);
}

/// port: FishMount.UseFish — a mounted fish (`Reserved1`) that is not busy: its song effect,
/// `Busy` for `UseCooldown`, `PlayAnimation` to the group.
#[crate::probe::hit]
pub fn use_fish(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if !ctx::has(world, e, RESERVED1) || ctx::has(world, e, BUSY) {
        return Ok(());
    }
    let sound = fields::str_or(world, e, "FishInteractSound", "");
    let p = world.get::<Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
    crate::combat::effects::run_at(world, &sound, rsf_physics::v3(p.x, p.y, p.z), rsf_physics::Vec3::ZERO, 0);
    let cooldown = fields::f32_or(world, e, "UseCooldown", 0.0);
    clear_busy_later(world, e, super::Timer::FishClearBusy, cooldown);
    ctx::rpc_group(world, e, "PlayAnimation", Args::new());
    Ok(())
}

/// port: SkullTrophy.Save — network only: with exactly one item, its `name` and `streamerName ??
/// name` (`Item.GetName(false/true)`); otherwise an existing message's names are emptied.
#[crate::probe::hit]
pub fn save_skull_trophy(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if info.for_disk || !ctx::is(world, e, "SkullTrophy") {
        return;
    }
    let inv = world.get::<LootInventory>(e).map(|c| &c.0.items);
    match inv.filter(|i| i.len() == 1).map(|i| i[0].unmodelled.as_deref()) {
        Some(item) => {
            let name = item.and_then(|p| p.name.clone());
            let streamer = item.and_then(|p| p.streamer_name.clone()).or_else(|| name.clone());
            msg.skull_trophy = Some(Box::new(SkullTrophy { player_name: name, streamer_name: streamer }));
        }
        None => {
            if let Some(t) = msg.skull_trophy.as_deref_mut() {
                t.player_name = Some(String::new());
                t.streamer_name = Some(String::new());
            }
        }
    }
}

/// port: DeployedFigurine.Server_Poke — not busy: `Hurt(HurtPerUse, Generic)` without
/// protection, `Busy` for `UseCooldown`. A poke that would kill it is not followed by `Die`.
#[crate::probe::hit]
pub fn poke_figurine(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, BUSY) {
        return Ok(());
    }
    let hurt = fields::f32_or(world, e, "HurtPerUse", 0.0);
    let health = crate::combat::state::health(world, e);
    crate::combat::hurt::set_health(world, e, (health - hurt).max(0.0));
    ctx::update(world, e);
    crate::combat::hurt::set_just_attacked(world, e);
    let cooldown = fields::f32_or(world, e, "UseCooldown", 0.0);
    clear_busy_later(world, e, super::Timer::FigurineClearBusy, cooldown);
    Ok(())
}

/// port: HuntingTrophy.ServerRequestSubmit — needs a head item in the trophy's first slot; heads
/// (`HeadEntity` trophy data) are not simulated, so nothing is mounted.
#[crate::probe::hit]
pub fn trophy_submit(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: HuntingTrophy.ServerRequestClear — only with trophy data, which never exists here.
#[crate::probe::hit]
pub fn trophy_clear(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: EaselDeployable.Server_StartPainting — empty in vanilla.
/// port: EaselDeployable.Server_StopPainting
#[crate::probe::hit]
pub fn easel_noop(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: ImageStorageEntity.ImageRequested — queued through `ServerFileRequestQueue`, whose
/// `SendRequestedImage` finds no image without FileStorage: no reply.
#[crate::probe::hit]
pub fn image_requested(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: SprayCanSpray_Freehand.Server_AddPointMidSpray — only the
/// editing player's, set by `BeginFreehandSpray`, which never succeeds here (no freehand
/// unlock): a line has no editor, so both are ignored.
/// port: SprayCanSpray_Freehand.Server_FinishEditing
#[crate::probe::hit]
pub fn freehand_noop(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}
