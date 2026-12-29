//! The spray can (colours, decals, wallpaper reskins; other reskins: `reskin`) and the wallpaper tool's modes and
//! skins. Skin ownership: our players own no inventory skins, so only the free wallpapers pass
//! `CheckSkinOwnership`. TODO(exact): the wallpaper tool's own skins still take 0 only.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::ItemOwnershipAmount;

use super::fields;
use crate::base::flags::{BUSY, DISABLED, RESERVED1};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::building::{Block, wallpaper};
use crate::entity::bounds::StoredRotation;
use crate::entity::player::{Player, model_flags};
use crate::entity::player_held::get_held_entity;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, Transform};
use crate::math::Vec3;
use rsf_physics::{Vec3 as PVec3, v3};

/// `GameTip.Styles.Error`.
pub(super) const ERROR: i32 = 5;
pub(super) const PLAYER_IN_AIR: (&str, &str) = ("error_playerinair", "You must be on the ground");
pub(super) const SKIN_NOT_OWNED: (&str, &str) = ("error_skinnotowned", "Skin not owned");
/// `ModelState.Flag.Flying`.
const FLYING: i32 = 0x40;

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

pub(super) fn find(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

pub(super) fn set_busy(world: &mut World, can: Entity, delay: f32) {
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

/// port: SprayCan.OnHeldChanged — put away: no longer busy. `paintingLine` is never set (`begin_freehand_spray`).
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, can: Entity) {
    if ctx::is(world, can, "SprayCan") && ctx::has(world, can, DISABLED) {
        clear_busy(world, can);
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
    if let Some(mut b) = world.get_mut::<Block>(e) {
        if b.custom_colour != colour {
            b.custom_colour = colour;
            ctx::update_now(world, e);
            ctx::rpc_group(world, e, "RefreshSkin", Args::new());
            // TODO: GlobalNetworkHandler.TrySendNetworkUpdate
        }
        return Ok(());
    }
    if crate::entity::components_port::components(world, e).iter().any(|c| c.type_name == "SprayCanColorChangeEntityComponent") {
        update_color(world, e, colour);
    }
    Ok(())
}

/// port: SprayCanColorChangeEntityComponent.Server_UpdateColor — `currentColorIndex` lives in the record's `simpleUint`.
/// Gotcha: compared before it is clamped, so a value past the end is sent every time.
// TODO: OnEntityDeployed's Server_UpdateFromPlayerPreferredColor (the client's convar, default 0)
#[crate::probe::hit]
fn update_color(world: &mut World, e: Entity, colour: u32) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(count) = world.resource::<crate::truth::Prefabs>().color_swap.dataset_of(prefab).map(|d| d.entries.len() as u32) else { return };
    let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e) else { return };
    if r.0.simple_uint.as_ref().map_or(0, |c| c.value) == colour {
        return;
    }
    let value = if colour >= count { count.wrapping_sub(1) } else { colour };
    r.0.simple_uint = Some(Box::new(rsf_proto::generated::protobuf::SimpleUInt { value }));
    ctx::update_now(world, e);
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
    let point = r.vector3().or_kick(rpc)?;
    let skin = r.i32().or_kick(rpc)?;
    let at = Vec3::new(pos.x, pos.y, pos.z);
    if dist(at, position(world, rpc.player)) > 4.5 || skin != 0 {
        return Ok(());
    }
    let path = fields::str_or(world, rpc.target, "SprayDecalEntityRef", "assets/prefabs/tools/spraycan/sprays/spray.decal.prefab");
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(&path) else { return Ok(()) };
    let q = facing(at.into(), v3(normal.x, normal.y, normal.z), v3(point.x, point.y, point.z));
    let rot = q.euler;
    if crate::plugins::interact_hooks::spray_create(world, rpc.target, [at.x, at.y, at.z], [rot.x, rot.y, rot.z]) {
        return Ok(());
    }
    let one = Vec3::new(1.0, 1.0, 1.0);
    if let Some(e) = crate::entity::spawn::create_prefab_with(world, None, prefab, at, rot, one, q) {
        let share = crate::entity::held::owner_item_take_ownership(world, rpc.target);
        if let Some(s) = share
            && let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e)
        {
            r.0.ownership = Some(Box::new(ItemOwnershipAmount { username: s.username, reason: s.reason, amount: s.amount }));
        }
        super::decal::on_deployed(world, e, rpc.player);
        crate::lifecycle::server_init(world, e);
        ctx::update_now(world, e);
    }
    if !crate::guns::fire::infinite_ammo(world, rpc.player) {
        let loss = fields::f32_or(world, rpc.target, "ConditionLossPerSpray", 2.5);
        crate::entity::held::owner_item_lose_condition(world, rpc.target, loss);
    }
    Ok(())
}

/// Flat on the surface at `at`, towards `point` on it, with a 90° roll.
fn facing(at: PVec3, normal: PVec3, point: PVec3) -> StoredRotation {
    use crate::math::unity;
    // UnityEngine.Plane(normal, at).ClosestPointOnPlane(point)
    let n = unity::normalized_v(normal);
    let distance = -unity::dot_v(n, at);
    let on_plane = point - n * (unity::dot_v(n, point) + distance);
    let look = unity::look_rotation(unity::normalized_v(on_plane - at), normal);
    StoredRotation::new(unity::mul(look, unity::euler(v3(0.0, 0.0, 90.0))))
}

pub(super) fn on_ground(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.model_state.flags & model_flags::ON_GROUND != 0)
}

pub(super) fn flying(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.model_state.flags & FLYING != 0)
}

/// port: SprayCan.ChangeWallpaper — the paper goes on turned to 0.
#[crate::probe::hit]
pub fn change_wallpaper(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let id = r.u64().or_kick(rpc)?;
    let skin = r.i32().or_kick(rpc)?;
    let side = usize::from(!r.bool().or_kick(rpc)?);
    let Some(block) = find(world, id).filter(|&e| wallpaper::has_side(world, e, side)) else { return Ok(()) };
    if !valid_wallpaper_reskin(world, rpc.target, rpc.player, block, side, skin) {
        return Ok(());
    }
    let prefab = world.get::<crate::entity::Networkable>(block).map_or(0, |n| n.prefab_id);
    let paper = world.resource::<crate::building::BuildingDefs>().wallpaper.find_skin(prefab, side, skin);
    wallpaper::set(world, block, paper, side, 0.0);
    ctx::rpc_group(world, rpc.target, "Client_ReskinResult", Args::new().i32(1).u64(id));
    let cooldown = fields::f32_or(world, rpc.target, "SprayCooldown", 1.2);
    set_busy(world, rpc.target, cooldown);
    Ok(())
}

/// port: SprayCan.ValidateWallpaperReskin — flying does not count as on the ground here.
#[crate::probe::hit]
fn valid_wallpaper_reskin(world: &mut World, _can: Entity, player: Entity, block: Entity, side: usize, target_skin: i32) -> bool {
    if !super::access::can_build(world, player) {
        return false;
    }
    if !on_ground(world, player) {
        crate::base::toast(world, player, ERROR, PLAYER_IN_AIR);
        return false;
    }
    if target_skin != 0 && !wallpaper::settings::check_skin_ownership(target_skin) {
        crate::base::toast(world, player, ERROR, SKIN_NOT_OWNED);
        return false;
    }
    wallpaper::sight::can_see_socket(world, block, player, side)
}

/// port: SprayCanSpray.Server_RequestWaterClear — none of the liquid is used.
#[crate::probe::hit]
pub fn request_water_clear(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if menu_water_clear_show_if(world, rpc.target, rpc.player) {
        crate::entity::kill::kill(world, rpc.target);
    }
    Ok(())
}

/// port: SprayCanSpray.Menu_WaterClear_ShowIf — a vessel in hand with anything in it.
#[crate::probe::hit]
pub fn menu_water_clear_show_if(world: &World, _spray: Entity, player: Entity) -> bool {
    get_held_entity(world, player)
        .filter(|&h| ctx::is(world, h, "BaseLiquidVessel"))
        .is_some_and(|v| crate::liquid::fill::amount_held(world, player, v) > 0)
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

/// port: WallpaperPlanner.SERVER_ChangeWallpaperToolSkin — category 1..3 (0 throws) and skin 0 (else an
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
    if category == 0 {
        // GetItemDefForCategory(0) is null
        return Err(rpc.err());
    }
    let mode = world.get::<WallpaperMode>(rpc.target).map_or(-1, |m| m.0);
    ctx::update(world, rpc.target);
    ctx::rpc_group(world, rpc.target, "CLIENT_ChangeSkin", Args::new().u64(0).i32(mode));
    Ok(())
}
