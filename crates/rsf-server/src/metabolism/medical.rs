//! `MedicalTool` (bandage, syringe): the `UseSelf` / `UseOther` RPCs and
//! `BasePlayer.OnMedicalToolApplied`. The large medkit is an `ItemModConsume` (eaten).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::consume::{add_health, apply_change};
use crate::building::pay::use_items;
use crate::entity::attack::start_attack_cooldown;
use crate::entity::held::Held;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, flags, life};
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
        let target = NetReader::new(&msg.args)
            .u64()
            .map_err(|_| RpcError::InHandler("UseOther"))?;
        use_other(world, player, tool, target);
    }
    Ok(true)
}

/// port: BasePlayer.CanInteract — alive, awake, not wounded (no spectating, restraints,
/// telephones or transfer protection here).
pub fn can_interact(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| {
        p.lifestate == life::ALIVE
            && !p.has(flags::SLEEPING)
            && !p.has(crate::combat::wounded::WOUNDED)
    })
}

/// The tool's owner item: (uid, itemid, amount).
fn owner_item(world: &World, player: Entity, tool: Entity) -> Option<(u64, i32, i32)> {
    let uid = world.get::<Held>(tool)?.item_uid;
    let item = world.get::<PlayerInventory>(player)?.containers.item(uid)?;
    Some((uid, item.itemid, item.amount))
}

/// port: MedicalTool.UseSelf
pub fn use_self(world: &mut World, player: Entity, tool: Entity) {
    if !verify_client_attack(world, player, tool) {
        world.entity_mut(tool).insert(NetworkDirty);
        return;
    }
    if can_interact(world, player) && owner_item(world, player, tool).is_some_and(|i| i.2 > 0) {
        apply(world, player, player, tool);
    }
}

/// port: MedicalTool.UseOther — a player within 4 m (`IMedicalToolTarget`: players only).
pub fn use_other(world: &mut World, player: Entity, tool: Entity, target: u64) {
    if !verify_client_attack(world, player, tool) {
        world.entity_mut(tool).insert(NetworkDirty);
        return;
    }
    let can_other = fields(world, tool).is_some_and(|f| f.can_use_on_other);
    let has_amount = owner_item(world, player, tool).is_some_and(|i| i.2 > 0);
    let Some(&to) = world.resource::<NetIndex>().0.get(&NetId(target)) else {
        return;
    };
    let near = |w: &World| {
        let p = |e: Entity| w.get::<Transform>(e).map(|t| t.position);
        let (Some(a), Some(b)) = (p(to), p(player)) else {
            return false;
        };
        let d = rsf_physics::Vec3::from(a) - rsf_physics::Vec3::from(b);
        d.x * d.x + d.y * d.y + d.z * d.z < OTHER_DISTANCE_SQR
    };
    if can_interact(world, player)
        && has_amount
        && can_other
        && world.get::<Player>(to).is_some()
        && near(world)
    {
        apply(world, player, to, tool);
    } else {
        tracing::debug!(target: "rsf_server::validate", "UseOther: refused (interact {}, amount {has_amount}, near {})", can_interact(world, player), near(world));
    }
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
