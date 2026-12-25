//! Weapon racks, mannequins and hitch troughs (`rsf_deploy::racks`, docs/server/DEPLOYABLES.md
//! § Racks): the RPCs, ServerInit, Save and `+rsf.scenario` calls.

pub(crate) mod env;
mod mannequin_env;
mod rack_env;
pub mod scenario;
pub mod trough;

use bevy_ecs::prelude::*;
use rsf_deploy::racks::{self, ClothingSave, Hitch};
use rsf_proto::generated::global::{ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    Entity as ProtoEntity, IOEntity, Mannequin as ProtoMannequin, MannequinClothingItem,
};

use super::Handler;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::item::container_flags::CLOTHING;
use crate::loot::LootInventory;
pub use mannequin_env::with_mannequin;
pub use rack_env::with_rack;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "WeaponRack.ReqMountWeapon" => req_mount_weapon,
        "WeaponRack.ReqMountBackSlot" => req_mount_back_slot,
        "WeaponRack.ReqSwapWeapon" => req_swap_weapon,
        "WeaponRack.ReqTakeWeapon" => req_take_weapon,
        "WeaponRack.ReqTakeAll" => req_take_all,
        "WeaponRack.ReqUnloadWeapon" => req_unload_weapon,
        "WeaponRack.LoadWeaponAmmo" => load_weapon_ammo,
        "Mannequin.Server_ChangePose" => server_change_pose,
        "Mannequin.Server_RequestSwap" => server_request_swap,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    ClearEquipping,
}

impl Timer {
    pub const ALL: [Self; 1] = [Self::ClearEquipping];

    pub fn method(self) -> &'static str {
        match self {
            Self::ClearEquipping => "Mannequin.ClearEquipping",
        }
    }
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Racks(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::ClearEquipping => {
            with_mannequin(world, e, |env, m| racks::clear_equipping(env, m));
        }
    }
}

fn full(world: &World, e: Entity) -> bool {
    world.get::<LootInventory>(e).is_none_or(|c| c.0.items.len() as i32 == c.0.capacity)
}

/// `(gridCellIndex, rotation)` of a mount request; `None` for a full rack or cell -1.
fn mount_args(world: &World, rpc: &Rpc) -> Result<Option<(i32, i32)>, RpcError> {
    if full(world, rpc.target) {
        return Ok(None);
    }
    let mut r = rpc.read();
    let cell = r.i32().or_kick(rpc)?;
    if cell == -1 {
        return Ok(None);
    }
    Ok(Some((cell, r.i32().or_kick(rpc)?)))
}

/// port: WeaponRack.ReqMountWeapon
#[crate::probe::hit]
fn req_mount_weapon(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some((cell, rot)) = mount_args(world, rpc)? {
        let p = ctx::net_id(world, rpc.player);
        with_rack(world, rpc.target, |env, r| racks::mount_held(env, r, p, cell, rot));
    }
    Ok(())
}

/// port: WeaponRack.ReqMountBackSlot
#[crate::probe::hit]
fn req_mount_back_slot(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some((cell, rot)) = mount_args(world, rpc)? {
        let p = ctx::net_id(world, rpc.player);
        with_rack(world, rpc.target, |env, r| racks::mount_back_slot(env, r, p, cell, rot));
    }
    Ok(())
}

/// port: WeaponRack.ReqSwapWeapon — the held item's belt position is where the rack's weapon goes.
#[crate::probe::hit]
fn req_swap_weapon(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let cell = r.i32().or_kick(rpc)?;
    if cell == -1 {
        return Ok(());
    }
    let rot = r.i32().or_kick(rpc)?;
    let Some(belt) = world.get::<PlayerInventory>(rpc.player).and_then(|i| i.active().map(|i| i.position)) else { return Ok(()) };
    let p = ctx::net_id(world, rpc.player);
    with_rack(world, rpc.target, |env, r| racks::swap_player_weapon(env, r, p, cell, belt, rot));
    Ok(())
}

/// `rpc`'s Int32, `None` for -1.
fn index_arg(rpc: &Rpc) -> Result<Option<i32>, RpcError> {
    let n = rpc.read().i32().or_kick(rpc)?;
    Ok((n != -1).then_some(n))
}

/// port: WeaponRack.ReqTakeWeapon
#[crate::probe::hit]
fn req_take_weapon(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(n) = index_arg(rpc)? {
        let p = ctx::net_id(world, rpc.player);
        with_rack(world, rpc.target, |env, r| racks::give_player_weapon(env, r, p, n, -1, true, true));
    }
    Ok(())
}

/// port: WeaponRack.ReqTakeAll
#[crate::probe::hit]
fn req_take_all(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(n) = index_arg(rpc)? {
        let p = ctx::net_id(world, rpc.player);
        with_rack(world, rpc.target, |env, r| racks::give_player_all_weapons(env, r, p, n));
    }
    Ok(())
}

/// port: WeaponRack.ReqUnloadWeapon
#[crate::probe::hit]
fn req_unload_weapon(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(n) = index_arg(rpc)? {
        let p = ctx::net_id(world, rpc.player);
        with_rack(world, rpc.target, |env, r| racks::unload_weapon(env, r, p, n));
    }
    Ok(())
}

/// port: WeaponRack.LoadWeaponAmmo (RPC)
#[crate::probe::hit]
fn load_weapon_ammo(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let mut r = rpc.read();
    let (grid, ammo) = (r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?);
    let p = ctx::net_id(world, rpc.player);
    with_rack(world, rpc.target, |env, r| racks::load_weapon_ammo(env, r, p, grid, ammo));
    Ok(())
}

/// port: Mannequin.Server_ChangePose (RPC)
#[crate::probe::hit]
fn server_change_pose(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let p = ctx::net_id(world, rpc.player);
    with_mannequin(world, rpc.target, |env, m| racks::change_pose(env, m, p));
    Ok(())
}

/// port: Mannequin.Server_RequestSwap (RPC)
#[crate::probe::hit]
fn server_request_swap(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let p = ctx::net_id(world, rpc.player);
    with_mannequin(world, rpc.target, |env, m| racks::request_swap(env, m, p));
    Ok(())
}

/// port: Mannequin.OnInventoryFirstCreated (a fresh inventory's flags: Clothing) and
/// WeaponRack.ServerInit (InitShared, the grid from the loaded slots). The children system spawns
/// the rack lights and the hitch trough's water storage.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if mannequin_env::mannequin(world, e).is_some() {
        if let Some(mut c) = world.get_mut::<LootInventory>(e)
            && c.0.flags == 0
        {
            c.0.flags = CLOTHING;
        }
        if let Some(mut rec) = world.get_mut::<Restored>(e)
            && let Some(b) = rec.0.base_entity.as_deref_mut()
            && b.sync_vars.as_ref().is_none_or(|v| v.len() < 4)
        {
            b.sync_vars = Some(vec![0; 4]);
        }
    } else if rack_env::rack_def(world, e).is_some() {
        // every weapon rack prefab's allowedContents is -1 (entities.json); loot::server_init
        // makes Generic
        if let Some(mut c) = world.get_mut::<LootInventory>(e) {
            c.0.allowed_contents = -1;
        }
        with_rack(world, e, |_, _| ());
    }
}

/// port: WeaponRack.Save
/// port: Mannequin.Save
/// port: HitchTrough.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(rack) = rack_env::saved_rack(world, e) {
        msg.weapon_rack = Some(Box::new(rack));
    } else if mannequin_env::mannequin(world, e).is_some() {
        let items = world.get::<LootInventory>(e).map_or(&[][..], |c| &c.0.items[..]).iter().map(|i| ClothingSave {
            item_id: i.itemid,
            skin: i.skin,
            uid: i.uid,
            reserved_int_0: i.instance_data.as_ref().map_or(0, |d| d.data_int),
        });
        let clothing_items = racks::save_mannequin(items)
            .into_iter()
            .map(|c| MannequinClothingItem { item_id: c.item_id, skin: c.skin, uid: ItemId(c.uid), reserved_int_0: c.reserved_int_0 })
            .collect();
        msg.mannequin = Some(Box::new(ProtoMannequin { clothing_items }));
    } else if ctx::is(world, e, "HitchTrough") {
        let io = msg.io_entity.get_or_insert_with(|| Box::new(IOEntity::default()));
        let mut h = Hitch::default();
        racks::load_hitch(&mut h, Some((io.generic_ent_ref1.0, io.generic_ent_ref2.0)));
        let (a, b) = racks::save_hitch(&h);
        (io.generic_ent_ref1, io.generic_ent_ref2) = (NetworkableId(a), NetworkableId(b));
    }
}
