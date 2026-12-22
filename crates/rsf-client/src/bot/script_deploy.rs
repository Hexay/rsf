//! `deploy <itemid> <target prefab>`: a slot deployable (a lock, a storage monitor) onto the
//! nearest target: wield the item, stand by the target, `Deployer.DoDeploy(ray, entityID)`.
//! `onto <itemid> <prefab> <foundation prefab> [dist]`: Planner DoPlace of the item's deployable on top of the
//! nearest foundation (a tool cupboard, which wants construction), standing on it as siege's guns do, or on the
//! ground `dist` m from its centre (a pool table, whose deploy volume covers the foundation).
//! `hold <itemid> <ms>`: wield a planner item, `Planner.StartDurationPlace`, stand still for `ms`; the `place`
//! after it passes a deployable's `holdToPlaceDuration` (a legacy shelter's 1.5 s, give or take 0.5).

use rsf_net::Vector3;
use rsf_proto::generated::unityengine::Vector3 as PVec3;
use serde_json::json;

use super::agent::Bot;
use super::script_ent::{approach, missing, nearest, prefab_id};
use super::steps::eye;
use super::templates::siege::on_top;
use crate::error::Result;

const START_DURATION_PLACE: u32 = 3_892_284_151;

pub async fn onto(bot: &mut Bot, item: i32, short: &str, target: &str, dist: Option<f32>) -> Result<()> {
    let Some(prefab) = prefab_id(bot, short) else { return missing(bot, "onto", short) };
    let Some(t) = nearest(bot, target) else { return missing(bot, "onto", target) };
    let Some(h) = bot.wield(item, 1).await? else { return missing(bot, "onto", "item") };
    let (mut stand, at) = on_top(&bot.view().pos, &t.pos);
    if let Some(d) = dist {
        let (dx, dz) = (stand.x - at.x, stand.z - at.z);
        let k = d / dx.hypot(dz).max(1e-3);
        (stand.x, stand.z) = (at.x + dx * k, at.z + dz * k);
        let Some(y) = bot.sh.ground(stand.x, stand.z) else { return missing(bot, "onto", "map") };
        stand.y = y + 0.05;
    }
    bot.teleport_exact(stand.x, stand.y, stand.z).await?;
    bot.idle(3_000).await?;
    bot.place_on(h.entity, prefab, &at, (t.id, 0), PVec3 { x: 0.0, y: 1.0, z: 0.0 }).await?;
    bot.idle(600).await?;
    bot.holster().await
}

pub async fn hold(bot: &mut Bot, item: i32, ms: u64) -> Result<()> {
    let Some(h) = bot.wield(item, 1).await? else { return missing(bot, "hold", "item") };
    bot.rpc_named(("Planner", "StartDurationPlace", START_DURATION_PLACE), h.entity, Vec::new(), json!([]), 0).await?;
    bot.idle(ms).await
}

pub async fn deploy(bot: &mut Bot, item: i32, target: &str) -> Result<()> {
    let Some(t) = nearest(bot, target) else { return missing(bot, "deploy", target) };
    let Some(h) = bot.wield(item, 1).await? else { return missing(bot, "deploy", "item") };
    approach(bot, &t).await?;
    let at = Vector3 { y: t.pos.y + 0.3, ..t.pos.clone() };
    let from = eye(&bot.view());
    let d = [at.x - from.x, at.y - from.y, at.z - from.z];
    let l = d.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-3);
    let mut args = Vec::with_capacity(32);
    for f in [from.x, from.y, from.z, d[0] / l, d[1] / l, d[2] / l] {
        args.extend_from_slice(&f.to_le_bytes());
    }
    args.extend_from_slice(&t.id.to_le_bytes());
    bot.rpc_named(("Deployer", "DoDeploy", 0), h.entity, args, json!([t.id]), 1000).await?;
    bot.idle(600).await?;
    bot.holster().await
}
