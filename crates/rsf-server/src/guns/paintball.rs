//! `PaintballGun`: the owner's paintball colour stamped on the item each time it is drawn.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::ItemInstanceData;

use crate::entity::Networkable;
use crate::entity::held::{Held, entity_flags, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::truth::{Prefabs, StringPool};

fn is_paintball_gun(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("PaintballGun"))
}

/// `BasePlayer.server_paintballColor`: only `Server_PaintballColorChanged` (unported) sets it,
/// so it is the loaded save's value, else 0.
fn paintball_color(world: &World, player: Entity) -> i32 {
    world
        .get::<crate::persist::disk::DiskOnly>(player)
        .and_then(|d| d.0.base_player.as_deref())
        .map_or(0, |b| b.paintball_color)
}

/// port: PaintballGun.OnHeldChanged — drawn (`Deployed`) with an owner: the item's
/// `instanceData.dataInt` = the owner's colour, `MarkDirty`, then
/// `ClientRPC_ReceivePaintballColorChanged(int)` to the network group.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, e: Entity) {
    let Some(h) = world.get::<Held>(e) else { return };
    let (held, uid) = (h.flags & entity_flags::HELD != 0, h.item_uid);
    if !held || !is_paintball_gun(world, e) {
        return;
    }
    let Some(owner) = owner_player(world, e) else { return };
    let color = paintball_color(world, owner);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(owner)
        && let Some((c, i)) = inv.containers.find(uid)
    {
        let top = &mut inv.containers.0[c];
        top.items[i].instance_data.get_or_insert_with(|| Box::new(ItemInstanceData::default())).data_int = color;
        top.dirty = true;
    }
    let id = world.resource::<StringPool>().get("ClientRPC_ReceivePaintballColorChanged");
    crate::entity::rpc::rpc_to_group(world, e, id, color.to_le_bytes().to_vec());
}
