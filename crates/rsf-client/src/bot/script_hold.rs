//! Steps that set up or tear down state for later steps (docs/net/REPRO.md § Scripts): `wield
//! <itemid>` (held until another step wields or holsters), `mount <prefab>` (seated until
//! `dismount`; an `rpc` while seated calls from the seat), `kill <prefab>` (`entid kill` of the
//! nearest one, a global one however far: a patrol heli that would hurt later runs' bots).

use super::agent::Bot;
use super::script_ent::{missing, nearest};
use crate::error::Result;

pub async fn wield(bot: &mut Bot, itemid: i32) -> Result<()> {
    match bot.wield(itemid, 1).await? {
        Some(_) => Ok(()),
        None => missing(bot, "wield", "the item"),
    }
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
