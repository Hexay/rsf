//! `deploy <itemid> <target prefab>`: a slot deployable (a lock, a storage monitor) onto the
//! nearest target: wield the item, stand by the target, `Deployer.DoDeploy(ray, entityID)`.

use rsf_net::Vector3;
use serde_json::json;

use super::agent::Bot;
use super::script_ent::{approach, missing, nearest};
use super::steps::eye;
use crate::error::Result;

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
