//! Base-life templates: boxes, loot, code locks, crafting, deploy and pick up.

use serde_json::{Value, json};

use crate::bot::agent::Bot;
use crate::bot::observe::Outcome;
use crate::bot::shared::LockedBox;
use crate::bot::steps::{eye, item, prefab, str_arg};
use crate::bot::view::{NEARBY, Near};
use crate::error::Result;

const RPC_OPEN_LOOT: u32 = 331_989_034;
const DO_DEPLOY: u32 = 3_001_117_906;
const RPC_CHANGE_CODE: u32 = 4_013_784_361;
const TRY_LOCK: u32 = 2_626_067_433;
const UNLOCK_WITH_CODE: u32 = 418_605_506;
const RPC_PICKUP_START: u32 = 1_191_093_595;

fn skipped(bot: &Bot, template: &str, why: &str) {
    bot.note("template", template, json!(why), &Outcome::failed(why));
}

/// A box we just placed, else the nearest storage container around.
async fn some_box(bot: &mut Bot) -> Result<Option<Near>> {
    if let Some(b) = bot.place_box().await? {
        return Ok(Some(b));
    }
    let v = bot.view();
    Ok(v.near_of(&bot.sh.truth, "StorageContainer").find(|n| n.dist < NEARBY).cloned())
}

async fn approach(bot: &mut Bot, at: &Near, stand: f32) -> Result<bool> {
    let ok = bot.walk_to(&at.pos, stand).await?;
    let aim = rsf_net::Vector3 { y: at.pos.y + 0.4, ..at.pos.clone() };
    bot.face(&aim)?;
    Ok(ok)
}

/// Opens `target`'s loot, moves one of our items in and one item out, closes.
async fn loot_shuffle(bot: &mut Bot, target: &Near) -> Result<()> {
    approach(bot, target, 1.5).await?;
    bot.rpc_named("StorageContainer", "RPC_OpenLoot", RPC_OPEN_LOOT, target.id, Vec::new(), Value::Null, 900)
        .await?;
    let v = bot.view();
    let Some(&into) = v.loot_containers.first() else {
        return bot.end_loot().await.map(|_| ());
    };
    // Only resources go in: tools moved into a box would starve the other templates.
    let ours: Vec<u64> = v
        .items
        .iter()
        .filter(|i| [item::WOOD, item::STONES, item::CLOTH].contains(&i.itemid))
        .map(|i| i.uid)
        .collect();
    if let Some(&uid) = bot.rng.pick(&ours) {
        bot.move_item(uid, into).await?;
    }
    let v = bot.view();
    if let Some(&(uid, _)) = bot.rng.pick(&v.loot_items) {
        bot.move_item(uid, v.main_uid).await?;
    }
    bot.end_loot().await.map(|_| ())
}

pub async fn box_loot(bot: &mut Bot) -> Result<()> {
    match some_box(bot).await? {
        Some(b) => loot_shuffle(bot, &b).await,
        None => Ok(skipped(bot, "box_loot", "no box placed or near")),
    }
}

pub async fn lock_box(bot: &mut Bot) -> Result<()> {
    let Some(b) = bot.place_box().await? else {
        return Ok(skipped(bot, "lock_box", "box not placed"));
    };
    let Some(h) = bot.wield(item::CODE_LOCK, 1).await? else {
        return Ok(skipped(bot, "lock_box", "no code lock in hand"));
    };
    approach(bot, &b, 1.5).await?;
    let v = bot.view();
    let from = eye(&v);
    let mut args = Vec::new();
    for f in [from.x, from.y, from.z, b.pos.x - from.x, b.pos.y - from.y, b.pos.z - from.z] {
        args.extend(f.to_le_bytes());
    }
    args.extend(b.id.to_le_bytes());
    bot.rpc_named("Deployer", "DoDeploy", DO_DEPLOY, h.entity, args, json!({"target": b.id}), 1000)
        .await?;
    let Some(lock) = bot.new_entity(&v, prefab::CODE_LOCK, 8.0) else {
        return Ok(skipped(bot, "lock_box", "no lock appeared"));
    };
    let code = format!("{:04}", bot.rng.below(10_000));
    let mut a = str_arg(&code);
    a.push(0);
    bot.rpc_named("CodeLock", "RPC_ChangeCode", RPC_CHANGE_CODE, lock.id, a, json!([code, false]), 700)
        .await?;
    bot.rpc_named("CodeLock", "TryLock", TRY_LOCK, lock.id, Vec::new(), Value::Null, 700)
        .await?;
    bot.sh.board.borrow_mut().locks.push(LockedBox {
        owner: bot.idx,
        box_id: b.id,
        lock_id: lock.id,
        code,
        pos: b.pos.clone(),
    });
    bot.holster().await
}

pub async fn try_lock(bot: &mut Bot) -> Result<()> {
    let locks: Vec<LockedBox> = bot.sh.board.borrow().locks.iter().filter(|l| l.owner != bot.idx).cloned().collect();
    let Some(l) = bot.rng.pick(&locks).cloned() else {
        return Ok(skipped(bot, "try_lock", "no foreign lock"));
    };
    let at = Near { id: l.box_id, prefab: prefab::WOODBOX, pos: l.pos.clone(), flags: 0, dist: 0.0, parent: 0, player: None };
    if !approach(bot, &at, 1.5).await? {
        return Ok(skipped(bot, "try_lock", "lock out of reach"));
    }
    let wrong = if l.code == "0000" { "1111" } else { "0000" };
    for code in [wrong, l.code.as_str()] {
        bot.rpc_named("CodeLock", "UnlockWithCode", UNLOCK_WITH_CODE, l.lock_id, str_arg(code), json!([code]), 800)
            .await?;
    }
    loot_shuffle(bot, &at).await
}

pub async fn craft(bot: &mut Bot) -> Result<()> {
    for (id, n) in [(item::WOOD, 1000), (item::STONES, 300), (item::CLOTH, 40)] {
        bot.ensure_item(id, n).await?;
    }
    let recipes = [item::SPEAR, item::STONE_HATCHET, item::BOX, item::CAMPFIRE, item::BANDAGE, item::HAMMER];
    let id = *bot.rng.pick(&recipes).unwrap_or(&item::SPEAR);
    let line = format!("craft.add {id} 1");
    bot.intent("console", "craft.add", json!([id, 1]), 0, 1500, |c| c.console(&line))
        .await
        .map(|_| ())
}

pub async fn deploy_pickup(bot: &mut Bot) -> Result<()> {
    let Some(b) = bot.place_box().await? else {
        return Ok(skipped(bot, "deploy_pickup", "box not placed"));
    };
    bot.wield(item::HAMMER, 1).await?;
    approach(bot, &b, 1.5).await?;
    bot.rpc_named("BaseCombatEntity", "RPC_PickupStart", RPC_PICKUP_START, b.id, Vec::new(), Value::Null, 1000)
        .await?;
    bot.holster().await
}
