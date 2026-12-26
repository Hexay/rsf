//! Hand vector invokers of the item menu's mods: `this` is the mod by its type, its fields the item definition's; the
//! item is the one the recorded player's save holds.

use bevy_ecs::prelude::*;
use serde_json::{Map, Value};

use super::{Cmd, Mods, device, menu_mods, run_mod, swap};
use crate::entity::inventory::PlayerInventory;
use crate::probe::V;
use crate::truth::ItemDefinitions;
use crate::vector::{Cx, FromProbe, FromValue, Vector, items};

type Out = Result<Option<Value>, String>;

/// `item` and `player`, and `this`'s place in the item's mods.
fn decode(world: &World, v: &Vector) -> Result<(Cmd, Mods, usize), String> {
    let uid = v.args.get("item").and_then(|i| i.get("item")?.as_u64()).ok_or("arg item not recorded")?;
    let player = Entity::from_probe(&mut Cx::new(world, v), "player")?;
    // a mod after the one that used the item up still gets the command, so the item may be in no container
    let cmd = Cmd { player, uid };
    let itemid = items::nodes(v, items::ITEM).find(|n| n.v.get("uid").and_then(Value::as_u64) == Some(uid)).and_then(items::info);
    let mods = itemid.and_then(|id| world.resource::<ItemDefinitions>().get(id)).map(menu_mods).unwrap_or_default();
    let ty = v.this().map(|n| n.ty.as_str()).ok_or("this: no pre node")?;
    let at = mods.iter().position(|(kind, _)| kind == ty).ok_or_else(|| format!("{ty}: not a mod of the item's definition"))?;
    Ok((cmd, mods, at))
}

fn server_command(world: &mut World, v: &Vector) -> Out {
    let (cmd, mods, at) = decode(world, v)?;
    let command = v.args.get("command").and_then(Value::as_str).ok_or("arg command not recorded")?;
    run_mod(world, cmd, &mods, at, command);
    Ok(None)
}

fn do_action(world: &mut World, v: &Vector) -> Out {
    let (cmd, mods, at) = decode(world, v)?;
    swap::do_action(world, cmd, &mods[at].1);
    Ok(None)
}

fn do_repair(world: &mut World, v: &Vector) -> Out {
    let uid = v.this().and_then(|n| n.v.get("uid")?.as_u64()).ok_or("Item.uid not recorded")?;
    let id = v.pre.nodes.iter().find(|n| n.ty == "BasePlayer").and_then(|n| n.id).ok_or("no BasePlayer node")?;
    let player = crate::vector::net_entity(world, &Value::from(id))?.ok_or("the player is not in the bench")?;
    let cmd = Cmd { player, uid };
    let lost = v.args.get("maxLossFraction").and_then(f32::from_value).ok_or("arg maxLossFraction not recorded")?;
    let at = cmd.container(world).ok_or_else(|| format!("item {uid} is not in the recorded player's inventory"))?;
    device::do_repair(world, cmd, lost);
    let (condition, max) = cmd.item(world).and_then(|i| i.condition).unwrap_or_default();
    // ours keeps `MarkDirty` on the container
    let dirty = world.get::<PlayerInventory>(player).is_some_and(|inv| inv.containers.0[at].dirty);
    items::put_this(Map::from_iter([
        ("_condition".into(), V::F32(condition).json()),
        ("_maxCondition".into(), V::F32(max).json()),
        ("dirty".into(), V::Bool(dirty).json()),
    ]));
    Ok(None)
}

macro_rules! invokers {
    ($($tag:literal => $f:ident $by_value:literal),* $(,)?) => {$(
        crate::probe::inventory::submit! {
            crate::vector::Invoker { tag: $tag, site: concat!(module_path!(), "::", stringify!($f)), params: None, by_value: $by_value, call: $f }
        }
    )*};
}

invokers! {
    "ItemModUnwrap.ServerCommand" => server_command false,
    "ItemModUpgrade.ServerCommand" => server_command false,
    "ItemModOpenWrapped.ServerCommand" => server_command false,
    "ItemModWrap.ServerCommand" => server_command false,
    "ItemModReload.ServerCommand" => server_command false,
    "ItemModRepair.ServerCommand" => server_command false,
    "ItemModSetFrequency.ServerCommand" => server_command false,
    "ItemModPager.ServerCommand" => server_command false,
    "ItemModAssociatedEntityMobile.ServerCommand" => server_command false,
    "ItemModSwap.DoAction" => do_action false,
    "Item.DoRepair" => do_repair true,
}
