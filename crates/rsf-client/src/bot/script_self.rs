//! Steps on the bot's own player (docs/net/REPRO.md § Scripts): `self`, `say`, `facing`.

use rsf_proto::generated::protobuf::{Item, ItemContainer};
use serde_json::json;

use super::agent::Bot;
use super::script_ent::{approach, missing, nearest};
use super::script_move::find;
use crate::error::Result;

fn own_item<T>(bot: &mut Bot, itemid: &str, of: impl Fn(&Item) -> T) -> Result<Option<T>> {
    let Ok(id) = itemid.parse() else { return Ok(None) };
    let own: Vec<&ItemContainer> = bot.client()?.state.inventory.containers.iter().flatten().collect();
    Ok(find(&own, id).map(of))
}

/// `uid:<itemid>`, `held:<itemid>` (its entity), `i32:<n>`, `u32:<n>`, `bool:<0|1>`, `str:<word>`, `at:<dx>,<dy>,<dz>` (off our position), `vec:<x>,<y>,<z>`,
/// `crc:<prefab>` (the nearest sculpture's), `looted:<n>` (uid of the open loot's n-th item, from 0),`phone:<prefab>` (the nearest such phone's number, else the newest sent one's: a phone in another's hand), `net:<prefab>` (its
/// id), `sent:<prefab>` (the newest such one's id, however far), `to:<prefab>` (unit vector from our eyes to 1 m above it), `hex:<raw>`, `bytes:<hex>` (with its length in front).
fn encode(bot: &mut Bot, arg: &str) -> Result<Option<Vec<u8>>> {
    let (kind, v) = arg.split_once(':').unwrap_or((arg, ""));
    Ok(match kind {
        "uid" => own_item(bot, v, |i| i.uid.0)?.map(|u| u.to_le_bytes().to_vec()),
        "held" => own_item(bot, v, |i| i.held_entity.0)?.map(|u| u.to_le_bytes().to_vec()),
        "i32" => v.parse::<i32>().ok().map(|n| n.to_le_bytes().to_vec()),
        "u32" => v.parse::<u32>().ok().map(|n| n.to_le_bytes().to_vec()),
        "looted" => v.parse().ok().and_then(|n: usize| bot.view().loot_items.get(n).map(|i| i.0.to_le_bytes().to_vec())),
        "phone" => {
            let id = nearest(bot, v).map(|n| n.id).or(newest_sent(bot, v)?);
            id.and_then(|id| bot.client().ok()?.cache.get(id)?.phone_number).map(|n| n.to_le_bytes().to_vec())
        }
        "crc" => {
            let id = nearest(bot, v).map(|n| n.id);
            id.and_then(|id| bot.client().ok()?.cache.get(id)?.sync_vars.get(..4).map(<[u8]>::to_vec))
        }
        "net" if v == "self" => Some(bot.view().own_id.to_le_bytes().to_vec()),
        "net" => nearest(bot, v).map(|n| n.id.to_le_bytes().to_vec()),
        "sent" => newest_sent(bot, v)?.map(|id| id.to_le_bytes().to_vec()),
        "to" => nearest(bot, v).map(|n| {
            let from = super::steps::eye(&bot.view());
            let (x, y, z) = (n.pos.x - from.x, n.pos.y + 1.0 - from.y, n.pos.z - from.z);
            let len = (x * x + y * y + z * z).sqrt().max(1e-6);
            [x / len, y / len, z / len].iter().flat_map(|f| f.to_le_bytes()).collect()
        }),
        "hex" => bytes_of(v),
        "bytes" => bytes_of(v).map(|b| [&(b.len() as u32).to_le_bytes(), &b[..]].concat()),
        "bool" => Some(vec![u8::from(v == "1")]),
        "str" => Some([&(v.len() as u32).to_le_bytes(), v.as_bytes()].concat()),
        "at" | "vec" => {
            let xyz: Vec<f32> = v.split(',').filter_map(|s| s.parse().ok()).collect();
            let [x, y, z] = xyz[..] else { return Ok(None) };
            let p = bot.view().pos;
            let v = if kind == "at" { [p.x + x, p.y + y, p.z + z] } else { [x, y, z] };
            Some(v.iter().flat_map(|f| f.to_le_bytes()).collect())
        }
        _ => None,
    })
}

fn newest_sent(bot: &mut Bot, short: &str) -> Result<Option<u64>> {
    let sent: Vec<_> = bot.client()?.cache.iter().map(|e| (e.id, e.prefab_id)).collect();
    Ok(sent.into_iter().filter(|e| bot.sh.truth.short(e.1).eq_ignore_ascii_case(short)).map(|e| e.0).max())
}

fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect()
}

/// `self <Type.Method> <args…>`: an RPC on our own player.
pub async fn rpc(bot: &mut Bot, method: &str, args: &[String]) -> Result<()> {
    let own = bot.view().own_id;
    call(bot, own, "self", method, args).await
}

/// `heldargs <itemid> <Type.Method> <args…>`: wields the item, then `self`'s RPC on its held entity.
pub async fn held(bot: &mut Bot, itemid: i32, method: &str, args: &[String]) -> Result<()> {
    let Some(h) = bot.wield(itemid, 1).await? else { return missing(bot, "heldargs", "the item") };
    call(bot, h.entity, "heldargs", method, args).await
}

/// `shoot <weapon itemid> <ammo itemid> <m/s> <prefab> [bone]`: from where it stands, one shot at the nearest one and its
/// hit, on `bone` (StringPool id; a player-shaped NPC's hit without one is refused).
pub async fn shoot(bot: &mut Bot, weapon: i32, ammo: (i32, f32), prefab: &str, bone: u32) -> Result<()> {
    let Some(h) = bot.wield(weapon, 1).await? else { return missing(bot, "shoot", "the item") };
    let Some(t) = nearest(bot, prefab) else { return missing(bot, "shoot", prefab) };
    super::templates::fight::fire_at(bot, h.entity, &t, ammo, bone).await
}

/// `rpca <prefab> <Type.Method> <args…>`: walks up to the nearest one, unless seated, then `self`'s RPC on it.
pub async fn on_prefab(bot: &mut Bot, prefab: &str, method: &str, args: &[String]) -> Result<()> {
    let Some(n) = nearest(bot, prefab) else { return missing(bot, "rpca", prefab) };
    if bot.view().mounted == 0 && n.dist < super::view::NEARBY {
        approach(bot, &n).await?;
    }
    call(bot, n.id, "rpca", method, args).await
}

async fn call(bot: &mut Bot, target: u64, step: &str, method: &str, args: &[String]) -> Result<()> {
    let mut bytes = Vec::new();
    for a in args {
        let Some(b) = encode(bot, a)? else { return missing(bot, step, a) };
        bytes.extend(b);
    }
    let (ty, name) = method.split_once('.').unwrap_or(("", method));
    bot.rpc_named((ty, name, 0), target, bytes, json!(args), 700).await.map(drop)
}

/// `say <command…>`: a console command whose `uid:<itemid>` words become our item's uid, `net:<prefab>` ones the
/// nearest such entity's id, `sent:<prefab>` ones as in [`encode`] (a corpse on a deck).
pub async fn say(bot: &mut Bot, line: &str) -> Result<()> {
    let mut words = Vec::new();
    for w in line.split(' ') {
        let id = if let Some(item) = w.strip_prefix("uid:") {
            own_item(bot, item, |i| i.uid.0)?
        } else if let Some(prefab) = w.strip_prefix("net:") {
            nearest(bot, prefab).map(|n| n.id)
        } else if w.starts_with("sent:") {
            encode(bot, w)?.and_then(|b| b.try_into().ok()).map(u64::from_le_bytes)
        } else {
            words.push(w.to_owned());
            continue;
        };
        let Some(id) = id else { return missing(bot, "say", w) };
        words.push(id.to_string());
    }
    let (line, name) = (words.join(" "), words[0].clone());
    bot.intent("console", &name, json!(line), 0, 700, |c| c.console(&line)).await.map(drop)
}

/// `facing <prefab>`: looks at the middle of the nearest one, a player's height up.
pub async fn facing(bot: &mut Bot, prefab: &str) -> Result<()> {
    let Some(n) = nearest(bot, prefab) else { return missing(bot, "facing", prefab) };
    let mut at = n.pos;
    at.y += 1.0;
    bot.face(&at)
}
