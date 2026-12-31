//! `MedicalTool` (bandage, syringe): the `UseSelf` / `UseOther` RPCs and
//! `BasePlayer.OnMedicalToolApplied`. The large medkit is an `ItemModConsume` (eaten).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::consume::{add_health, apply_change};
use crate::building::pay::use_items;
use crate::entity::attack::start_attack_cooldown;
use crate::entity::held::Held;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, NetworkDirty, Networkable, Transform};
use crate::guns::verify::verify_client_attack;
use crate::melee::is_active_item;
use crate::net::Outbox;
use crate::truth::medical::MedicalFields;
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

pub const USE_OTHER: u32 = 789_049_461;
pub const USE_SELF: u32 = 2_918_424_470;

/// `MedicalTool.SERVER_VALID_OTHER_DISTANCE_SQR`.
const OTHER_DISTANCE_SQR: f32 = 16.0;

fn fields(world: &World, tool: Entity) -> Option<MedicalFields> {
    let id = world.get::<Networkable>(tool)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.medical
}

/// port: MedicalTool.OnRpcMessage — both RPCs guarded by `IsActiveItem`; `false` when not a
/// medical tool RPC.
#[crate::probe::hit]
pub fn on_rpc(
    world: &mut World,
    player: Entity,
    tool: Entity,
    msg: &RpcMessage,
) -> Result<bool, RpcError> {
    if (msg.name_id != USE_SELF && msg.name_id != USE_OTHER) || fields(world, tool).is_none() {
        return Ok(false);
    }
    if !is_active_item(world, player, tool) {
        tracing::debug!(target: "rsf_server::validate", "RPC {}: IsActiveItem failed", msg.name_id);
        return Ok(true);
    }
    if msg.name_id == USE_SELF {
        use_self(world, player, tool);
    } else {
        use_other(world, player, tool, &msg.args).map_err(|_| RpcError::InHandler("UseOther"))?;
    }
    Ok(true)
}

pub use crate::loot::pickup::can_interact;

/// The tool's owner item: (uid, itemid, amount).
fn owner_item(world: &World, player: Entity, tool: Entity) -> Option<(u64, i32, i32)> {
    let uid = world.get::<Held>(tool)?.item_uid;
    let item = world.get::<PlayerInventory>(player)?.containers.item(uid)?;
    Some((uid, item.itemid, item.amount))
}

/// port: MedicalTool.UseSelf
#[crate::probe::hit]
pub fn use_self(world: &mut World, player: Entity, tool: Entity) {
    if !verify_client_attack(world, player, tool) {
        world.entity_mut(tool).insert(NetworkDirty);
        return;
    }
    if can_interact(world, player) && owner_item(world, player, tool).is_some_and(|i| i.2 > 0) {
        apply(world, player, player, tool);
    }
}

/// port: MedicalTool.UseOther — a player or horse within 4 m (`IMedicalToolTarget`). The target is read
/// only once the tool may be used.
#[crate::probe::hit]
pub fn use_other(world: &mut World, player: Entity, tool: Entity, args: &[u8]) -> rsf_net::NetResult<()> {
    if !verify_client_attack(world, player, tool) {
        world.entity_mut(tool).insert(NetworkDirty);
        return Ok(());
    }
    let can_other = fields(world, tool).is_some_and(|f| f.can_use_on_other);
    let has_amount = owner_item(world, player, tool).is_some_and(|i| i.2 > 0);
    if !can_interact(world, player) || !has_amount || !can_other {
        tracing::debug!(target: "rsf_server::validate", "UseOther: refused (amount {has_amount}, on others {can_other})");
        return Ok(());
    }
    let target = NetReader::new(args).u64()?;
    let Some(&to) = world.resource::<NetIndex>().0.get(&NetId(target)) else {
        return Ok(());
    };
    let near = |w: &World| {
        let p = |e: Entity| w.get::<Transform>(e).map(|t| t.position);
        let (Some(a), Some(b)) = (p(to), p(player)) else {
            return false;
        };
        let d = rsf_physics::Vec3::from(a) - rsf_physics::Vec3::from(b);
        d.x * d.x + d.y * d.y + d.z * d.z < OTHER_DISTANCE_SQR
    };
    let itemid = owner_item(world, player, tool).map_or(0, |i| i.1);
    let target = world.get::<Player>(to).is_some() || crate::vehicle::horse_meal::is_valid_medical_tool_item(world, to, itemid);
    if target && near(world) {
        apply(world, player, to, tool);
    } else {
        tracing::debug!(target: "rsf_server::validate", "UseOther: refused (near {})", near(world));
    }
    Ok(())
}

/// `ClientRPC(Player("Reset"))`, `GiveEffectsTo`, `UseItemAmount(1)`, `StartAttackCooldown`.
fn apply(world: &mut World, from: Entity, to: Entity, tool: Entity) {
    if let (Some(conn), Some(id)) = (
        world.get::<Player>(from).and_then(|p| p.owner),
        world.get::<Networkable>(tool).map(|n| n.id),
    ) {
        let name = world.resource::<StringPool>().get("Reset");
        client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, Vec::new());
    }
    let Some((uid, itemid, amount)) = owner_item(world, from, tool) else {
        return;
    };
    let can_revive = fields(world, tool).is_some_and(|f| f.can_revive);
    let effects = world
        .resource::<ItemDefinitions>()
        .get(itemid)
        .and_then(|d| d.consumable.clone());
    match effects {
        Some(_) if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnHealingItemUse, tool, from) => {}
        Some(effects) if world.get::<Player>(to).is_none() => {
            let modifiers = world.resource::<ItemDefinitions>().get(itemid).map(|d| d.consumable_modifiers.clone()).unwrap_or_default();
            crate::vehicle::horse_meal::on_medical_tool_applied(world, to, &effects, &modifiers);
        }
        Some(effects) => on_medical_tool_applied(world, from, to, &effects, can_revive),
        None => tracing::warn!("No consumable for medicaltool: {itemid}"),
    }
    if amount <= 1 {
        let name = world
            .resource::<StringPool>()
            .get("Client_OnPreDestroyViaItemSpent");
        rpc_to_group(world, tool, name, Vec::new());
    }
    use_items(world, from, uid, 1);
    let delay = fields(world, tool).map_or(0.5, |f| f.repeat_delay);
    if world.get_entity(tool).is_ok() {
        start_attack_cooldown(world, tool, Some(from), delay);
    }
}

/// port: BasePlayer.OnMedicalToolApplied — someone else's tool revives a wounded player
/// (`StopWounded`), then each effect: Health straight onto health, the rest `ApplyChange`.
#[crate::probe::hit]
pub fn on_medical_tool_applied(
    world: &mut World,
    from: Entity,
    to: Entity,
    effects: &[crate::truth::consume::ConsumableEffect],
    can_revive: bool,
) {
    let wounded = world
        .get::<Player>(to)
        .is_some_and(|p| p.has(crate::combat::wounded::WOUNDED));
    if from != to && wounded && can_revive {
        if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnPlayerRevive, from, to) {
            return;
        }
        crate::combat::wounded::stop_wounded(world, to);
    }
    for e in effects {
        if e.kind == "Health" {
            add_health(world, to, e.amount);
        } else {
            apply_change(world, to, &e.kind, e.amount);
        }
    }
}
