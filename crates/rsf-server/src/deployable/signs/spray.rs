//! The spray can (colours, decals, reskins, wallpaper reskins) and the wallpaper tool's modes and
//! skins. Skin ownership: bots and our players own no inventory skins, so any nonzero skin fails
//! `CheckSkinOwnership` (`ItemSkin.HasUnlocked` free skins are not modelled).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::ItemOwnershipAmount;

use super::fields;
use crate::base::flags::{BUSY, RESERVED1};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::player::{Player, model_flags};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, Transform};
use crate::math::Vec3;

/// `GameTip.Styles.Error`.
const ERROR: i32 = 5;
/// `ModelState.Flag.Flying`.
const FLYING: i32 = 0x40;

/// `BuildingBlock.customColour`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CustomColour(pub u32);

/// `WallpaperPlanner.currentMode` (-1 until a mode is chosen).
#[derive(Component, Debug, Clone, Copy)]
pub struct WallpaperMode(pub i32);

fn timer() -> crate::deployable::Timer {
    crate::deployable::Timer::Signs(super::Timer::SprayClearBusy)
}

fn position(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position)
}

fn dist(a: Vec3, b: Vec3) -> f32 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt()
}

fn find(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn set_busy(world: &mut World, can: Entity, delay: f32) {
    ctx::set(world, can, BUSY, true);
    ctx::invoke(world, can, timer(), delay);
}

/// port: SprayCan.ClearBusy
#[crate::probe::hit]
pub fn clear_busy(world: &mut World, can: Entity) {
    let a = ctx::set_local(world, can, BUSY, false);
    let b = ctx::set_local(world, can, RESERVED1, false);
    if a || b {
        ctx::update(world, can);
    }
}

/// port: SprayCan.Server_SetEntityColour — `Busy` for 0.1 s, then a building block within 4 m
/// takes the colour (`SetCustomColour`: immediate update and `RefreshSkin`), else the entity's
/// first `SprayCanColorChangeEntityComponent`.
#[crate::probe::hit]
pub fn set_entity_colour(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let colour = r.u32().or_kick(rpc)?;
    set_busy(world, rpc.target, 0.1);
    if !super::access::can_build(world, rpc.player) {
        return Ok(());
    }
    let Some(e) = find(world, id) else { return Ok(()) };
    if dist(position(world, rpc.player), position(world, e)) > 4.0 {
        return Ok(());
    }
    if world.get::<crate::building::Block>(e).is_some()
        && world.get::<CustomColour>(e).map_or(0, |c| c.0) != colour
    {
        world.entity_mut(e).insert(CustomColour(colour));
        ctx::update_now(world, e);
        ctx::rpc_group(world, e, "RefreshSkin", Args::new());
        return Ok(());
    }
    if crate::entity::components_port::components(world, e).iter().any(|c| c.type_name == "SprayCanColorChangeEntityComponent") {
        // TODO: Server_UpdateColor needs EntityColorSwapLookup's datasets (not dumped)
        tracing::debug!("spray: colour component on {id} not ported");
    }
    Ok(())
}

/// port: SprayCan.CreateSpray — `Client_ChangeSprayColour(-1)`, `Busy` for `SprayCooldown`, then
/// a decal within 4.5 m of the can, facing out of the surface, holding a share of the can's
/// ownership (`OnDeployed`); the can loses `ConditionLossPerSpray`.
#[crate::probe::hit]
pub fn create_spray(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if ctx::has(world, rpc.target, BUSY) {
        return Ok(());
    }
    ctx::rpc_group(world, rpc.target, "Client_ChangeSprayColour", Args::new().i32(-1));
    let cooldown = fields::f32_or(world, rpc.target, "SprayCooldown", 1.2);
    set_busy(world, rpc.target, cooldown);
    let mut r = rpc.read();
    let pos = r.vector3().or_kick(rpc)?;
    let normal = r.vector3().or_kick(rpc)?;
    let _point = r.vector3().or_kick(rpc)?;
    let skin = r.i32().or_kick(rpc)?;
    let at = Vec3::new(pos.x, pos.y, pos.z);
    if dist(at, position(world, rpc.player)) > 4.5 || skin != 0 {
        return Ok(());
    }
    let path = fields::str_or(world, rpc.target, "SprayDecalEntityRef", "assets/prefabs/tools/spraycan/sprays/spray.decal.prefab");
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(&path) else { return Ok(()) };
    let rot = facing(Vec3::new(normal.x, normal.y, normal.z));
    if crate::plugins::interact_hooks::spray_create(world, rpc.target, [at.x, at.y, at.z], [rot.x, rot.y, rot.z]) {
        return Ok(());
    }
    let one = Vec3::new(1.0, 1.0, 1.0);
    if let Some(e) = crate::entity::spawn::create_prefab(world, prefab, at, rot, one) {
        let share = crate::entity::held::owner_item_take_ownership(world, rpc.target);
        if let Some(s) = share
            && let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e)
        {
            r.0.ownership = Some(Box::new(ItemOwnershipAmount { username: Some(s.username), reason: Some(s.reason), amount: s.amount }));
        }
        crate::lifecycle::server_init(world, e);
        ctx::update_now(world, e);
    }
    if !crate::guns::fire::infinite_ammo(world, rpc.player) {
        let loss = fields::f32_or(world, rpc.target, "ConditionLossPerSpray", 2.5);
        crate::entity::held::owner_item_lose_condition(world, rpc.target, loss);
    }
    Ok(())
}

/// Euler degrees looking along `n` [inferred: vanilla's LookRotation onto the plane plus a 90°
/// roll; the roll is dropped].
fn facing(n: Vec3) -> Vec3 {
    let l = (n.x * n.x + n.y * n.y + n.z * n.z).sqrt();
    if l < 1e-6 {
        return Vec3::ZERO;
    }
    let yaw = n.x.atan2(n.z).to_degrees();
    let pitch = (-n.y / l).asin().to_degrees();
    Vec3::new(pitch.rem_euclid(360.0), yaw.rem_euclid(360.0), 0.0)
}

fn on_ground(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.model_state.flags & model_flags::ON_GROUND != 0)
}

fn flying(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.model_state.flags & FLYING != 0)
}

/// port: SprayCan.ChangeItemSkin with ValidateReskin's toasts — in the air, an unowned skin.
/// Line of sight, monuments, `CanBeReskinned` and the reskin itself (skin 0 on a deployable)
/// are not ported.
#[crate::probe::hit]
pub fn change_item_skin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let skin = r.i32().or_kick(rpc)?;
    if find(world, id).is_none() || ctx::has(world, rpc.target, BUSY) {
        return Ok(());
    }
    if !on_ground(world, rpc.player) && !flying(world, rpc.player) {
        ctx::toast(world, rpc.player, ERROR, "error_playerinair", "You must be on the ground");
    } else if skin != 0 {
        ctx::toast(world, rpc.player, ERROR, "error_skinnotowned", "Skin not owned");
    }
    Ok(())
}

/// port: SprayCan.ChangeWallpaper — `HasWallpaper(side)` is tested before any toast, and no
/// block of ours carries wallpaper (wallpaper placement is not ported): nothing happens.
#[crate::probe::hit]
pub fn change_wallpaper(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    r.u64().or_kick(rpc)?;
    r.i32().or_kick(rpc)?;
    r.bool().or_kick(rpc)?;
    Ok(())
}

/// port: SprayCan.BeginFreehandSpray — `CanSprayFreehand` needs the freehand unlock item, which
/// no player of ours owns: always refused.
#[crate::probe::hit]
pub fn begin_freehand_spray(_world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    rpc.reject("CanSprayFreehand");
    Ok(())
}

/// port: WallpaperPlanner.SERVER_SwitchMode — a new mode 1..3: `CLIENT_SwitchMode(skin, mode)`
/// to the group (no update). Every category skin is 0: tool skins need owned skins.
#[crate::probe::hit]
pub fn switch_mode(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if crate::entity::held::owner_player(world, rpc.target) != Some(rpc.player) {
        return Ok(());
    }
    let mode = rpc.read().i32().or_kick(rpc)?;
    let current = world.get::<WallpaperMode>(rpc.target).map_or(-1, |m| m.0);
    if current == mode || !(1..=3).contains(&mode) {
        return Ok(());
    }
    world.entity_mut(rpc.target).insert(WallpaperMode(mode));
    ctx::rpc_group(world, rpc.target, "CLIENT_SwitchMode", Args::new().u64(0).i32(mode));
    Ok(())
}

/// port: WallpaperPlanner.SERVER_ChangeWallpaperToolSkin — category 0..3 and skin 0 (else an
/// unowned skin): an update and `CLIENT_ChangeSkin(skin, mode)` to the group.
#[crate::probe::hit]
pub fn change_tool_skin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let skin = r.i32().or_kick(rpc)?;
    let category = r.i32().or_kick(rpc)?;
    if crate::entity::held::owner_player(world, rpc.target) != Some(rpc.player)
        || !(0..=3).contains(&category)
        || skin != 0
    {
        return Ok(());
    }
    let mode = world.get::<WallpaperMode>(rpc.target).map_or(-1, |m| m.0);
    ctx::update(world, rpc.target);
    ctx::rpc_group(world, rpc.target, "CLIENT_ChangeSkin", Args::new().u64(0).i32(mode));
    Ok(())
}
