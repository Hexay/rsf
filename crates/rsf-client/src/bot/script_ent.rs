//! Script steps aimed at an entity named by its prefab file name (truth `entities.json`, case
//! ignored): `place`, `fill`, `rpc` (docs/net/REPRO.md § Scripts).

use rsf_net::Vector3;
use serde_json::{Value, json};

use super::agent::Bot;
use super::observe::Outcome;
use super::view::{NEARBY, Near};
use crate::error::Result;

/// `StorageContainer.RPC_OpenLoot` (surface id, used when the surface lacks the name).
pub const RPC_OPEN_LOOT: u32 = 331_989_034;
const RPC_OPEN_FUEL: u32 = 1_851_540_757;
/// Within `RPC_Server.MaxDistance(3)` / `IsVisible(3)` of the target with room to spare.
pub(super) const STAND: f32 = 1.5;
/// Within `Construction.maxplaceDistance` (10 m) of a socket target, outside its collider and a
/// quarry's DeployVolume (±8 m along the view).
const SOCKET_STAND: f32 = 9.5;
/// `PlayerEyes` height of a standing player.
const EYES: f32 = 1.5;

/// The one prefab id whose file name is `short`.
/// `short` = a prefab file name (unique) or a full asset path (`stone-ore` has three folders).
pub(super) fn prefab_id(bot: &Bot, short: &str) -> Option<u32> {
    // A script splits its words at spaces: "building%20core" in a path.
    let path = short.replace("%20", " ");
    let is = |p: &super::truth::Prefab| if short.contains('/') { p.path.eq_ignore_ascii_case(&path) } else { p.short.eq_ignore_ascii_case(short) };
    let mut ids = bot.sh.truth.prefabs.iter().filter(|(_, p)| is(p)).map(|(id, _)| *id);
    let id = ids.next()?;
    ids.next().is_none().then_some(id)
}

/// The nearest entity whose prefab file name is `short`, a child placed with its parents' yaw
/// (the view drops it); else a global one (network group 0: a hackable crate, the clan manager)
/// at its own position, however far.
pub(super) fn nearest(bot: &mut Bot, short: &str) -> Option<Near> {
    let v = bot.view();
    let t = &bot.sh.truth;
    let Some(n) = v.near.iter().find(|n| n.dist < NEARBY && t.short(n.prefab).eq_ignore_ascii_case(short)) else {
        // Gotcha: seated, our own position is mount-local, so `near` misses what we sit at.
        if v.mounted != 0 {
            let ents: Vec<_> = bot.client().ok()?.cache.iter().map(|e| (e.id, e.prefab_id, e.pos.clone(), e.flags, e.parent)).collect();
            let (id, prefab, pos, flags, parent) = ents.into_iter().find(|e| bot.sh.truth.short(e.1).eq_ignore_ascii_case(short))?;
            return Some(Near { id, prefab, pos, flags, dist: 0.0, parent, player: None });
        }
        let Some(mut g) = v.globals.iter().find(|n| t.short(n.prefab).eq_ignore_ascii_case(short)).cloned() else {
            let mut cached: Vec<_> = bot.client().ok()?.cache.iter().map(|e| (e.id, e.prefab_id, e.pos.clone(), e.parent)).collect();
            cached.retain(|e| bot.sh.truth.short(e.1).eq_ignore_ascii_case(short));
            tracing::info!(target: "rsf_client::script", short, pos = ?v.pos, near = v.near.len(), ?cached, "not found");
            return None;
        };
        g.pos = bot.client().ok()?.cache.get(g.id)?.pos.clone();
        g.dist = ((g.pos.x - v.pos.x).powi(2) + (g.pos.y - v.pos.y).powi(2) + (g.pos.z - v.pos.z).powi(2)).sqrt();
        return Some(g);
    };
    let mut n = n.clone();
    if n.parent != 0 && n.parent != v.own_id {
        let c = bot.client().ok()?;
        let mut at = c.cache.get(n.id)?.pos.clone();
        let mut parent = n.parent;
        for _ in 0..super::view::MAX_PARENTS {
            let Some(p) = (parent != 0).then(|| c.cache.get(parent)).flatten() else { break };
            let (s, k) = p.rot.y.to_radians().sin_cos();
            let (x, z) = (at.x * k + at.z * s, -at.x * s + at.z * k);
            at = Vector3 { x: p.pos.x + x, y: p.pos.y + at.y, z: p.pos.z + z };
            parent = p.parent;
        }
        n.pos = at;
    }
    Some(n)
}

pub(super) fn missing(bot: &mut Bot, step: &str, what: &str) -> Result<()> {
    bot.note("script", step, Value::Null, &Outcome::failed(format!("{what} not found")));
    bot.missed = Some(format!("{step}: {what} not found"));
    Ok(())
}

pub(super) async fn approach(bot: &mut Bot, n: &Near) -> Result<()> {
    approach_within(bot, n, bot.stand).await
}

async fn approach_within(bot: &mut Bot, n: &Near, stand: f32) -> Result<()> {
    bot.go_to(&n.pos, stand).await?;
    bot.face(&Vector3 { y: n.pos.y + 0.3, ..n.pos.clone() })
}

/// `beside <prefab>`: admin teleport 1 m past the nearest one, outward from its parent's centre
/// (else from our side), eyes at its height but not below ground: a child up on a deployable (a
/// quarry's switch 9.5 m up) that walking cannot reach.
pub async fn beside(bot: &mut Bot, short: &str) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "beside", short) };
    let from = match bot.client().ok().and_then(|c| c.cache.get(n.parent)) {
        Some(p) if n.parent != 0 => p.pos.clone(),
        _ => bot.view().pos,
    };
    let (dx, dz) = (n.pos.x - from.x, n.pos.z - from.z);
    let l = dx.hypot(dz).max(1e-3);
    let (x, z) = (n.pos.x + dx / l, n.pos.z + dz / l);
    let y = (n.pos.y - EYES).max(bot.sh.ground(x, z).map_or(f32::MIN, |g| g + 0.05));
    bot.teleport_exact(x, y, z).await?;
    bot.face(&n.pos)
}

/// `front <prefab> <dist>`: admin teleport `dist` m along the nearest root one's forward, facing
/// it: a seat's `CanPlayerSeeMountAnchor` capsule clears its own desk and chair only from the front.
pub async fn front(bot: &mut Bot, short: &str, dist: f32) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "front", short) };
    let Some(yaw) = bot.client().ok().and_then(|c| c.cache.get(n.id)).map(|e| e.rot.y.to_radians()) else {
        return missing(bot, "front", "rotation");
    };
    let (x, z) = (n.pos.x + yaw.sin() * dist, n.pos.z + yaw.cos() * dist);
    let Some(y) = bot.sh.ground(x, z) else { return missing(bot, "front", "map") };
    bot.teleport_exact(x, y + 0.05, z).await?;
    bot.face(&n.pos)
}

/// `place <itemid> <prefab> [ahead]`: Planner DoPlace of the item's deployable on the ground
/// `ahead` m (default 4) from us, or at `x z [y]` (y: over the terrain, a boat station's netting); waits for it to spawn.
pub async fn place(bot: &mut Bot, item: i32, short: &str, ahead: f32, at: Option<(f32, f32, Option<f32>)>) -> Result<()> {
    let Some(prefab) = prefab_id(bot, short) else { return missing(bot, "place", short) };
    let Some(h) = bot.wield(item, 1).await? else { return missing(bot, "place", "item") };
    let before = bot.view();
    let at = match at {
        Some((x, z, Some(y))) => Vector3 { x, y, z },
        Some((x, z, None)) => match bot.sh.ground(x, z) {
            Some(y) => Vector3 { x, y: y + 0.02, z },
            None => return missing(bot, "place", "map"),
        },
        None => bot.ground_ahead(ahead),
    };
    let o = bot.place_on_ground(h.entity, prefab, &at).await?;
    for _ in 0..8 {
        if bot.new_entity(&before, prefab, ahead + 8.0).is_some() || !o.toasts.is_empty() {
            break;
        }
        bot.idle(150).await?;
    }
    bot.holster().await
}

/// `socket <itemid> <prefab> <target prefab> <socket name>`: Planner DoPlace of the item's
/// deployable onto the nearest target's female socket (a quarry onto `survey_crater/sockets/snapto`).
pub async fn place_socket(bot: &mut Bot, item: i32, short: &str, (target, socket): (&str, &str)) -> Result<()> {
    let Some(prefab) = prefab_id(bot, short) else { return missing(bot, "socket", short) };
    let Some(t) = nearest(bot, target) else { return missing(bot, "socket", target) };
    let Some(sid) = bot.sh.truth.names.iter().find(|(_, n)| n.as_str() == socket).map(|(id, _)| *id) else {
        return missing(bot, "socket", socket);
    };
    let Some(h) = bot.wield(item, 1).await? else { return missing(bot, "socket", "item") };
    // Gotcha: walking up to a crater ends inside its collider: AntiHack NoClip, then the placement fails.
    approach_within(bot, &t, SOCKET_STAND).await?;
    let up = rsf_proto::generated::unityengine::Vector3 { x: 0.0, y: 1.0, z: 0.0 };
    bot.place_on(h.entity, prefab, &t.pos, (t.id, sid), up).await?;
    bot.idle(600).await?;
    bot.holster().await
}

/// `spawn <prefab> [ahead]`: admin `entity.spawn` of the prefab on the ground `ahead` m (default
/// 4) from us.
pub async fn spawn(bot: &mut Bot, short: &str, ahead: f32, at: Option<(f32, f32)>) -> Result<()> {
    let Some(prefab) = prefab_id(bot, short) else { return missing(bot, "spawn", short) };
    let at = match at {
        Some((x, z)) => match bot.sh.ground(x, z) {
            Some(y) => Vector3 { x, y, z },
            None => return missing(bot, "spawn", "map"),
        },
        None => bot.ground_ahead(ahead),
    };
    bot.spawn_entity(prefab, &at).await.map(drop)
}

/// `flat <x> <z> <radius>`: teleports to the flattest dry spot within `radius` of (x, z): the
/// least height spread over a 14 m square (a quarry's footprint, its SocketMod checks), on a
/// 10 m grid. Needs the map.
pub async fn teleport_flat(bot: &mut Bot, x: f32, z: f32, radius: f32) -> Result<()> {
    let spread = |bot: &Bot, cx: f32, cz: f32| -> Option<f32> {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for i in -7..=7 {
            for j in -7..=7 {
                let h = bot.sh.ground(cx + i as f32, cz + j as f32)?;
                (lo, hi) = (lo.min(h), hi.max(h));
            }
        }
        (lo > 3.0).then_some(hi - lo)
    };
    let n = (radius / 10.0) as i32;
    let best = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| (x + i as f32 * 10.0, z + j as f32 * 10.0)))
        .filter_map(|(cx, cz)| Some((spread(bot, cx, cz)?, cx, cz)))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((s, cx, cz)) = best else { return missing(bot, "flat", "dry ground") };
    bot.note("script", "flat", json!([cx, cz, s]), &Outcome::default());
    bot.teleport(cx, 0.0, cz).await.map(drop)
}

/// `wet <prefab> <x> <z> <radius> [dry]`: teleports onto dry ground `dry` m (default 6) from the
/// sea floor point (ground ≤ −1 m, 2 m grid) nearest (x, z) that has one, then `entity.spawn`s the
/// prefab on that floor (a water pump's intake under water). Needs the map. `rsf-physics coast`
/// lists spots outside every Prevent_Building volume.
pub async fn spawn_wet(bot: &mut Bot, short: &str, x: f32, z: f32, radius: f32, reach: f32) -> Result<()> {
    let Some(prefab) = prefab_id(bot, short) else { return missing(bot, "wet", short) };
    let dry = |bot: &Bot, wx: f32, wz: f32| {
        (0..8).map(|k| (k as f32 * 45f32).to_radians()).map(|a| (wx + reach * a.sin(), wz + reach * a.cos())).find(|&(dx, dz)| bot.sh.ground(dx, dz).is_some_and(|h| h > 0.5))
    };
    let n = (radius / 2.0) as i32;
    let mut spots: Vec<(f32, f32)> = (-n..=n).flat_map(|i| (-n..=n).map(move |j| (x + i as f32 * 2.0, z + j as f32 * 2.0))).collect();
    spots.sort_by(|a, b| (a.0 - x).hypot(a.1 - z).total_cmp(&(b.0 - x).hypot(b.1 - z)));
    let found = spots.into_iter().filter(|&(wx, wz)| bot.sh.ground(wx, wz).is_some_and(|h| h <= -1.0)).find_map(|(wx, wz)| Some(((wx, wz), dry(bot, wx, wz)?)));
    let Some(((wx, wz), (dx, dz))) = found else { return missing(bot, "wet", "sea floor") };
    bot.note("script", "wet", json!([wx, wz, dx, dz]), &Outcome::default());
    bot.teleport(dx, 0.0, dz).await?;
    let y = bot.sh.ground(wx, wz).unwrap_or(-1.0);
    bot.spawn_entity(prefab, &Vector3 { x: wx, y, z: wz }).await.map(drop)
}

/// `clear <radius>`: `entid kill` of every root non-player entity in view within `radius` m (ores,
/// trees, animals in a deployable's way), survey craters left alone.
pub async fn clear(bot: &mut Bot, radius: f32) -> Result<()> {
    let v = bot.view();
    let t = &bot.sh.truth;
    let ids: Vec<u64> = v
        .near
        .iter()
        .filter(|n| n.dist < radius && n.parent == 0 && n.player.is_none() && !t.short(n.prefab).eq_ignore_ascii_case("survey_crater"))
        .map(|n| n.id)
        .collect();
    bot.note("script", "clear", json!([v.near.len(), ids.len()]), &Outcome::default());
    for id in ids {
        let line = format!("entid kill {id}");
        bot.intent("console", "entid", json!(line), 0, 300, |c| c.console(&line)).await?;
    }
    Ok(())
}

/// `fill <prefab> <itemid> [amount] [slot]`: opens the nearest `prefab`'s loot, moves our stack of the
/// item into it (all of it when no amount; onto `slot`, a swap when occupied), ends the loot. `fuel`: a heli's fuel storage, which
/// opens only through the vehicle's RPC_OpenFuel.
pub async fn fill(bot: &mut Bot, short: &str, item: i32, amount: u32, slot: i8, fuel: bool) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "fill", short) };
    let Some(h) = bot.ensure_item(item, (amount as i32).max(1)).await? else { return missing(bot, "fill", "item") };
    approach(bot, &n).await?;
    let open = if fuel { ("PlayerHelicopter", "RPC_OpenFuel", RPC_OPEN_FUEL) } else { ("StorageContainer", "RPC_OpenLoot", RPC_OPEN_LOOT) };
    bot.rpc_named(open, n.id, Vec::new(), Value::Null, 900).await?;
    if let Some(&c) = bot.view().loot_containers.first() {
        let own = bot.view().own_id;
        let args = json!([h.uid, c, slot, amount]);
        bot.intent("rpc", "PlayerInventory.MoveItem", args, own, 600, |cl| {
            cl.act(crate::action::Action::MoveItem { item: h.uid, container: c, slot, amount })
        })
        .await?;
    }
    bot.end_loot().await.map(drop)
}

pub enum RpcArg<'a> {
    None,
    Strs(&'a [String]),
    Int(i32, Option<bool>),
    Bool(bool),
    Raw(&'a [u8]),
}

/// `rpc <prefab> <Type.Method> [id]`: the method on the nearest `prefab`, no arguments (`id`
/// when the surface lacks the name); `rpcs …`: one string argument; `rpci …`: one Int32 argument.
/// Seated, or at a far global (the clan manager), it calls from where the bot is.
pub async fn rpc(bot: &mut Bot, short: &str, method: &str, id: u32, arg: RpcArg<'_>) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "rpc", short) };
    let (ty, name) = method.split_once('.').unwrap_or(("", method));
    if bot.view().mounted == 0 && n.dist < NEARBY {
        approach(bot, &n).await?;
    }
    let (args, shown) = match arg {
        RpcArg::Strs(ts) => (ts.iter().flat_map(|t| [(t.len() as u32).to_le_bytes().as_slice(), t.as_bytes()].concat()).collect(), json!(ts)),
        RpcArg::Int(a, None) => (a.to_le_bytes().to_vec(), json!([a])),
        RpcArg::Int(a, Some(b)) => ([a.to_le_bytes().as_slice(), &[b as u8]].concat(), json!([a, b])),
        RpcArg::Bool(b) => (vec![b as u8], json!([b])),
        RpcArg::Raw(bytes) => (bytes.to_vec(), json!([bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()])),
        RpcArg::None => (Vec::new(), Value::Null),
    };
    bot.rpc_named((ty, name, id), n.id, args, shown, 1000).await.map(drop)
}

/// `swing`'s options after `n`: `centre`, `bone=<id>`, `at=x,y,z`.
pub(super) fn swing_aim(opts: &[&str], line: &str) -> std::result::Result<super::templates::Aim, String> {
    let bad = || format!("bad swing option in script line: {line}");
    let bone = opts.iter().find_map(|o| o.strip_prefix("bone=")).map_or(Ok(0), |s| s.parse().map_err(|_| bad()))?;
    let local = match opts.iter().find_map(|o| o.strip_prefix("at=")) {
        Some(s) => match s.split(',').map(str::parse::<f32>).collect::<std::result::Result<Vec<_>, _>>().map_err(|_| bad())?[..] {
            [x, y, z] => Some([x, y, z]),
            _ => return Err(bad()),
        },
        None => None,
    };
    Ok(super::templates::Aim { inside: opts.contains(&"centre"), bone, local })
}

/// `swing <itemid> <prefab> [n] [centre] [bone=<id>] [at=x,y,z]`: wields the item and swings it `n`
/// times (default 1) at the nearest `prefab` (a hammer's repair, a rock's damage), [`SWING_GAP`]
/// apart, aimed as [`Aim`](super::templates::Aim) says.
pub async fn swing(bot: &mut Bot, itemid: i32, short: &str, n: u32, how: &super::templates::Aim) -> Result<()> {
    let Some(t) = nearest(bot, short) else { return missing(bot, "swing", short) };
    let Some(h) = bot.wield(itemid, 1).await? else { return missing(bot, "swing", "the item") };
    approach(bot, &t).await?;
    for i in 0..n.max(1) {
        if i > 0 {
            bot.idle(SWING_GAP).await?;
        }
        super::templates::swing_at_point(bot, h.entity, &t, how).await?;
    }
    Ok(())
}

/// `swipe <itemid> <prefab>`: wields the card and sends `CardReader.ServerCardSwiped` (its held
/// entity's id) to the nearest `prefab` from where the bot stands (the reader wants ≤ 1 m, 2D).
pub async fn swipe(bot: &mut Bot, itemid: i32, short: &str) -> Result<()> {
    let Some(h) = bot.wield(itemid, 1).await? else { return missing(bot, "swipe", "the card") };
    let Some(n) = nearest(bot, short) else { return missing(bot, "swipe", short) };
    bot.rpc_named(("CardReader", "ServerCardSwiped", 0), n.id, h.entity.to_le_bytes().to_vec(), json!([h.entity]), 1000).await.map(drop)
}

/// `drive <prefab> <ms> [buttons]`: mounts the nearest one, holds `buttons` (default FORWARD)
/// for `ms`, dismounts.
pub async fn drive(bot: &mut Bot, short: &str, ms: u64, buttons: i32) -> Result<()> {
    let Some(n) = nearest(bot, short) else { return missing(bot, "drive", short) };
    if super::precond::mount(bot, &n).await?.is_none() {
        return missing(bot, "drive", "a seat that takes us");
    }
    bot.hold_buttons(buttons, ms).await?;
    super::precond::dismount(bot).await
}

/// Past the slowest melee repeatDelay (CooldownHack rejects a swing early), after the RPC's settle.
const SWING_GAP: u64 = 1000;
