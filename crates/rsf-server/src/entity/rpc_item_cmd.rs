//! `PlayerInventory.ItemCmd`: the drop command here, every other one handed back to the caller.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};

use super::inventory::{PlayerInventory, server_update, update_active_item};
use super::{NetIds, Transform, world_item};
use crate::item::container_flags::IS_LOCKED;
use crate::item::item_flags;
use crate::math::Vec3;
use crate::truth::ItemDefinitions;

/// `PlayerEyes.EyeOffset` (standing).
const EYE_HEIGHT: f32 = 1.5;

/// port: PlayerInventory.ItemCmd — args `ItemID, String command`, for "drop" an optional
/// `Int32 amount` and `Float` angle (`GetDropVelocity`). Locked items refuse; drop splits a
/// partial amount, then the `drop_item` gesture. Any other command comes back as
/// `(item uid, command)`: the caller runs `Item.ServerCommand`, then `ServerUpdate`. TODO: the
/// body→eyes line-of-sight check needs rsf-physics (W3).
pub fn item_cmd(world: &mut World, player: Entity, args: &[u8]) -> NetResult<Option<(u64, String)>> {
    let mut r = NetReader::new(args);
    let uid = r.u64()?;
    let cmd = r.string()?;
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return Ok(None);
    };
    let Some((from, i)) = inv.containers.find(uid) else {
        return Ok(None);
    };
    let item = inv.containers.0[from].items[i].clone();
    if item.has_flag(item_flags::IS_LOCKED) || inv.containers.0[from].flags & IS_LOCKED != 0 {
        return Ok(None);
    }
    if cmd != "drop" {
        return Ok(Some((uid, cmd)));
    }
    let amount = if r.remaining() >= 4 {
        r.i32()?
    } else {
        item.amount
    };
    let angle = if r.remaining() >= 4 { r.f32()? } else { 0.0 };
    let velocity = crate::item_physics::velocity::item_cmd_drop(world, player, angle);
    let eyes = world.get::<Transform>(player).map_or(Vec3::ZERO, |t| {
        Vec3::new(t.position.x, t.position.y + EYE_HEIGHT, t.position.z)
    });
    if inv.active_item == uid {
        update_active_item(world, player, 0);
    }
    let split_uid = (amount < item.amount).then(|| world.resource_mut::<NetIds>().take().0);
    let dropped = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        if let Some(new_uid) = split_uid {
            inv.containers.split(&defs, uid, amount.max(1), new_uid)
        } else {
            inv.containers.0[from].remove(uid)
        }
    });
    if let Some(mut d) = dropped {
        super::held_parent::on_left_player(world, &mut d);
        world_item::drop_moving(world, d, eyes, velocity);
    }
    super::rpc::signal_broadcast(world, player, super::rpc::SIGNAL_GESTURE, "drop_item", 0);
    server_update(world, player);
    Ok(None)
}
