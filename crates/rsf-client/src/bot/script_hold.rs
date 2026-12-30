//! Steps that set up or tear down state for later steps (docs/net/REPRO.md § Scripts): `wield
//! <itemid>` (held until another step wields or holsters), `mount <prefab>` (seated until
//! `dismount`; an `rpc` while seated calls from the seat), `kill <prefab>` (`entid kill` of the
//! nearest one, a global one however far: a patrol heli that would hurt later runs' bots).

use rsf_net::Vector3;
use serde_json::json;

use super::agent::Bot;
use super::script_ent::{approach, missing, nearest};
use crate::error::Result;

pub fn set_mouse(bot: &mut Bot, d: Vector3) -> Result<()> {
    if let Some(m) = bot.client()?.mover_mut() {
        m.mouse_delta = d;
    }
    Ok(())
}

pub async fn press(bot: &mut Bot, buttons: i32, ms: u64, (x, y): (f32, f32)) -> Result<()> {
    set_mouse(bot, Vector3 { x, y, z: 0.0 })?;
    bot.hold_buttons(buttons, ms).await?;
    set_mouse(bot, Vector3::default())
}

pub async fn wield(bot: &mut Bot, itemid: i32) -> Result<()> {
    match bot.wield(itemid, 1).await? {
        Some(_) => Ok(()),
        None => missing(bot, "wield", "the item"),
    }
}

/// `heldrpc <itemid> <Type.Method> [ms]`: a no-arg RPC on the wielded item's entity, then `ms` idle (`ms` is the whole gap
/// to the next step: a shell-by-shell reload is timed by the gun).
pub async fn held(bot: &mut Bot, itemid: i32, method: &str, ms: u64) -> Result<()> {
    let Some(h) = bot.wield(itemid, 1).await? else { return missing(bot, "heldrpc", "the item") };
    let (ty, name) = method.split_once('.').unwrap_or(("", method));
    bot.rpc_named((ty, name, 0), h.entity, Vec::new(), json!([]), 0).await?;
    bot.idle(ms).await
}

/// `rpch <itemid> <Type.Method> <target prefab> <hex>`: wields the item and calls the RPC on its
/// held entity, the arguments the nearest target's net id, then the bytes (`SprayCan.Server_SetEntityColour`).
pub async fn rpc_held(bot: &mut Bot, itemid: i32, method: &str, target: &str, bytes: &[u8]) -> Result<()> {
    let Some(t) = nearest(bot, target) else { return missing(bot, "rpch", target) };
    let Some(h) = bot.wield(itemid, 1).await? else { return missing(bot, "rpch", "the item") };
    approach(bot, &t).await?;
    let (ty, name) = method.split_once('.').unwrap_or(("", method));
    let args = [t.id.to_le_bytes().as_slice(), bytes].concat();
    bot.rpc_named((ty, name, 0), h.entity, args, json!({"at": t.id, "bytes": bytes}), 1000).await.map(drop)
}

pub async fn mount(bot: &mut Bot, short: &str) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "mount", short) };
    match super::precond::mount(bot, &n).await? {
        Some(_) => Ok(()),
        None => missing(bot, "mount", "a seat that takes us"),
    }
}

pub async fn dismount(bot: &mut Bot) -> Result<()> {
    super::precond::dismount(bot).await
}

pub async fn kill(bot: &mut Bot, short: &str) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "kill", short) };
    bot.kill_entity(n.id).await
}
