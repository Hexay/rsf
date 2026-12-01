//! IndustrialCrafter's RPCs: `RPC_OpenLoot` (its own `PlayerOpenLoot`) and `SvSwitch`.

use bevy_ecs::prelude::*;

use crate::deployable::ctx::Rpc;
use crate::entity::rpc_server::RpcError;
use crate::loot::{LootInventory, panel};

/// `BaseEntity.Flags.Open`.
const OPEN: i32 = 8;

fn is_crafter(world: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(world, e, "IndustrialCrafter")
}

/// port: IndustrialCrafter.RPC_OpenLoot (guard IsVisible(3)) → PlayerOpenLoot —
/// `NeedsBuildingPrivilegeToUse` needs `CanBuild`, `OnlyOneUser` refuses while open ("Already in
/// use"), then the loot, `Open` and `RPC_OpenLootPanel(LootPanelName)`. `false`: no crafter.
#[crate::probe::hit]
pub fn rpc_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    if !is_crafter(world, target) {
        return false;
    }
    if !crate::entity::guards::is_visible(world, target, player, 3.0)
        || world.get::<LootInventory>(target).is_none()
        || !crate::loot::pickup::can_interact(world, player)
    {
        return true;
    }
    let Some(base) = crate::deployable::ctx::prefab(world, target).map(|p| p.fields.base.clone()) else { return true };
    if base.needs_building_privilege_to_use && !crate::privilege::lookup::can_build(world, player) {
        return true;
    }
    if base.only_one_user && crate::base::flags::has(world, target, OPEN) {
        crate::conn::chat::chat_add(world, player, "Already in use".into());
        return true;
    }
    panel::clear(world, player);
    panel::start_looting(world, player, target);
    panel::set_open(world, target, true);
    crate::loot::player_loot::add_container(world, player, crate::loot::player_loot::LootRef::Inventory(target));
    panel::send_update(world, player);
    let name = crate::loot::container_io::fields(world, target).map_or_else(|| "generic".into(), |f| f.loot_panel_name);
    panel::open_panel(world, player, &name);
    true
}

/// port: IndustrialCrafter.SvSwitch — `SetSwitch(!IsOn())`.
#[crate::probe::hit]
pub fn sv_switch(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(id) = crate::io::node_id(world, rpc.target) else { return Ok(()) };
    super::super::with_io(world, |io| {
        let on = !io.n(id).is_on();
        rsf_io::virt::set_switch(io, id, on);
    });
    Ok(())
}
