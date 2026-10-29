//! The reach step: put an entity of a gap group's class within reach — wield its item, or
//! `entity.spawn` its prefab beside the bot (or reuse one near) — run a burst of the RPCs its
//! class chain declares on it, never-exercised first, then clean up (drop the item, kill the
//! spawn) so the world and the inventory stay small across scenarios.

use serde_json::json;

use super::agent::Bot;
use super::catalog;
use super::observe::Outcome;
use super::routes::Setup;
use super::view::Near;
use crate::action::Action;
use crate::error::Result;

/// RPCs per setup.
const BURST: usize = 6;
/// A spawned entity of the class this close is used instead of spawning another, m.
const REUSE: f32 = 15.0;

fn failed(bot: &Bot, class: &str, why: &str) -> Result<()> {
    bot.note("reach", class, json!(why), &Outcome::failed(why));
    Ok(())
}

pub async fn run(bot: &mut Bot, g: usize) -> Result<()> {
    let sh = bot.sh.clone();
    let group = &sh.gaps.groups[g];
    let class = group.class.clone();
    let Some(setup) = bot.rng.pick(&group.routes).copied() else { return Ok(()) };
    let label = match setup {
        Setup::Hold { itemid } => json!({"hold": itemid}),
        Setup::Spawn { prefab } => json!({"spawn": bot.sh.truth.short(prefab)}),
    };
    bot.note("reach", &class, label, &Outcome::default());
    match setup {
        Setup::Hold { itemid } => hold(bot, itemid, &class).await,
        Setup::Spawn { prefab } => spawn(bot, prefab, &class).await,
    }
}

async fn hold(bot: &mut Bot, itemid: i32, class: &str) -> Result<()> {
    let Some(h) = bot.wield(itemid, 1).await? else {
        return failed(bot, class, "item not in hand");
    };
    let Some(t) = bot.view().near.into_iter().find(|n| n.id == h.entity && h.entity != 0) else {
        bot.holster().await?;
        return failed(bot, class, "no held entity");
    };
    burst(bot, &t).await?;
    bot.holster().await?;
    if let Some(i) = bot.view().items.into_iter().find(|i| i.uid == h.uid) {
        let (item, amount) = (i.uid, i.amount);
        let args = json!([item, "drop", amount]);
        let own = bot.view().own_id;
        bot.intent("setup", "PlayerInventory.ItemCmd", args, own, 600, |c| c.act(Action::Drop { item, amount }))
            .await?;
    }
    Ok(())
}

async fn spawn(bot: &mut Bot, prefab: u32, class: &str) -> Result<()> {
    let v = bot.view();
    let near = v.near_of(&bot.sh.truth, class).find(|n| n.dist < REUSE && n.parent == 0).cloned();
    if let Some(t) = near {
        return burst(bot, &t).await;
    }
    let at = bot.ground_ahead(3.0);
    let Some(t) = bot.spawn_entity(prefab, &at).await? else {
        return failed(bot, class, "nothing spawned");
    };
    burst(bot, &t).await?;
    if bot.connected() {
        bot.kill_entity(t.id).await?;
    }
    Ok(())
}

/// Up to [`BURST`] RPCs its class chain declares, sent at `t`: never-exercised ones first, then
/// a random few of the rest.
async fn burst(bot: &mut Bot, t: &Near) -> Result<()> {
    let chain = bot.sh.truth.chain(t.prefab).to_vec();
    let rpcs = &bot.sh.surface.rpcs;
    let (mut open, mut done): (Vec<usize>, Vec<usize>) = (0..rpcs.len())
        .filter(|i| rpcs[*i].generic() && chain.contains(&rpcs[*i].ty))
        .partition(|i| bot.sh.times_exercised(&rpcs[*i].key()) == 0);
    shuffle(bot, &mut open);
    shuffle(bot, &mut done);
    for i in open.into_iter().chain(done).take(BURST) {
        if !bot.connected() || bot.view().dead {
            break;
        }
        catalog::run_rpc(bot, i, std::slice::from_ref(t)).await?;
    }
    Ok(())
}

fn shuffle(bot: &mut Bot, xs: &mut [usize]) {
    for i in (1..xs.len()).rev() {
        xs.swap(i, bot.rng.below(i + 1));
    }
}
