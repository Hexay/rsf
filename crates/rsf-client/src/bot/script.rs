//! `rsf-client bot --script <file>`: one fixed step sequence per bot instead of the scenario
//! loop, for `botfarm repro` (docs/net/REPRO.md § Scripts). One step per line, `#` comments:
//! `template <name>` · `teleport <x> <z>` · `give <itemid> <amount>` · `drop <itemid> <amount>` · `console <command…>` ·
//! `box` (place a wooden box) · `open` (open the nearest storage container, end the loot) ·
//! `place <itemid> <prefab> [ahead]` · `socket <itemid> <prefab> <target prefab> <socket>` ·
//! `spawn <prefab> [ahead]` · `flat <x> <z> <radius>` · `wet <prefab> <x> <z> <radius>` · `fill <prefab> <itemid> [amount]` · `rpc <prefab> <Type.Method> [id]`
//! · `rpcs <prefab> <Type.Method> <text>` · `rpci <prefab> <Type.Method> <i32>` · `rpcx <prefab> <Type.Method> <hex>` (script_ent.rs) · `deploy <itemid> <prefab>` (script_deploy.rs) ·
//! `swing <itemid> <prefab> [n] [centre] [bone=<id>] [at=x,y,z]` · `throw <itemid> <prefab> [scale]` (script_throw.rs) · `wire <out prefab> <slot> <in prefab> <slot>` (script_wire.rs) ·`voice <bytes>` (one raw VoiceData) · `wield`/`mount`/`dismount`/`kill` (script_hold.rs) · `only <bot> <step…>` ·
//! `wait <ms>` · `joined [ms]` (every bot's join done) · `god` (join with `global.god` on). After the steps the bot writes `placed-<bot>.json` to `--out`: the entities that
//! appeared near it since its join, for the next run's reset.

use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};
use tracing::warn;

use super::agent::Bot;
use super::observe::Outcome;
use super::scenario;
use super::script_ent::{self, RpcArg};
use super::script_need;
use super::templates::Template;
use crate::error::{ClientError, Result};

/// Classes `placed.json` leaves out: what walks in by itself.
const NOT_PLACED: [&str; 3] = ["BasePlayer", "BaseNpc", "BaseNPC2"];
/// Ticks after the join before the newest net id in view is taken.
const SETTLE_MS: u64 = 1000;

#[derive(Debug, Clone)]
pub enum Step {
    Template(Template),
    Teleport(f32, f32),
    /// `walk <x> <z>`: on foot (`walk_to`), crossing network cells as a player does, not a Teleport.
    Walk(f32, f32),
    Give(i32, i32),
    /// `drop <itemid> <amount>`: ItemCmd drop of the first stack holding that item.
    Drop(i32, i32),
    Console(String),
    PlaceBox,
    Open,
    Place(i32, String, f32, Option<(f32, f32, Option<f32>)>),
    Socket(i32, String, String, String),
    Deploy(i32, String),
    Onto(i32, String, String, super::script_deploy::Spot),
    Hold(i32, u64),
    /// `spawn <prefab> [ahead] [x z]`: at (x, z) when given, else `ahead` m off in a random direction.
    Spawn(String, f32, Option<(f32, f32)>),
    Flat(f32, f32, f32),
    /// `wet <prefab> <x> <z> <radius> [dry]` (script_ent.rs).
    Wet(String, f32, f32, f32, f32),
    Clear(f32),
    /// `animals <radius>` · `strict` · `need <prefab> [within]` · `hurt <itemid> <prefab> [n] [at=…]` (script_need.rs).
    Animals(f32),
    Strict,
    /// `try <step…>`: under `strict`, a step the script goes on without.
    Try(Box<Step>),
    Stand(f32),
    Need(String, f32),
    Lacks(i32),
    Hurt(i32, String, u32, super::templates::Aim),
    Beside(String),
    Front(String, f32),
    /// `fill` (StorageContainer.RPC_OpenLoot) / `fuel` (a heli's PlayerHelicopter.RPC_OpenFuel).
    Fill(String, i32, u32, i8, bool),
    /// `take <prefab> [count]` (script_loot.rs).
    Take(String, u32),
    /// `move <itemid> <main|belt|wear|worn|loot|itemid> [loot]` (script_move.rs).
    Move(i32, String, bool),
    /// `itemcmd <itemid> <command>`, `study <itemid>`: ItemCmd of the first one in the inventory or the open loot.
    ItemCmd(i32, String),
    /// `wake`: end sleeping (after a `console respawn`).
    Wake,
    /// `script_self`'s
    OnSelf(String, Vec<String>),
    HeldArgs(i32, String, Vec<String>),
    Shoot(i32, (i32, f32), String, u32),
    RpcArgs(String, String, Vec<String>),
    Say(String),
    Facing(String),
    Rpc(String, String, u32),
    /// `rpcs <prefab> <Type.Method> <text>`: one string argument.
    RpcStr(String, String, Vec<String>),
    /// `rpci <prefab> <Type.Method> <i32> [0|1]`: an Int32 argument, then a Bool if given.
    RpcInt(String, String, i32, Option<bool>),
    /// `rpcb <prefab> <Type.Method> <0|1>`: one Bool argument (`ElectricSwitch.RPC_Switch`).
    RpcBool(String, String, bool),
    /// `rpcx <prefab> <Type.Method> <hex>`: raw argument bytes (a `msg.read.Proto<T>()` body).
    RpcRaw(String, String, Vec<u8>),
    /// `rpch <itemid> <Type.Method> <target prefab> <hex>` (script_hold.rs).
    RpcHeld(i32, String, String, Vec<u8>),
    Wait(u64),
    /// `joined [ms]`: idles until every bot's join has finished (joined or failed), at most `ms`
    /// (60000).
    Joined(u64),
    /// `god`: joins with `global.god` on (applied at the join, wherever the line stands).
    God,
    /// `voice <bytes>`: one raw VoiceData packet, payload `i as u8` for i in 0..bytes.
    Voice(usize),
    /// `swing <itemid> <prefab> [n] [centre] [bone=<StringPool id>] [at=x,y,z]` (script_ent.rs).
    Swing(i32, String, u32, super::templates::Aim),
    /// `swipe <itemid> <prefab>` (script_ent.rs); `throw <itemid> <prefab> [scale]` (script_throw.rs; scale default 1).
    Swipe(i32, String),
    Throw(i32, String, f32),
    /// `hurl <itemid> <prefab> <m/s>` (script_throw.rs).
    Hurl(i32, String, f32),
    /// `wire|hose|pipe <out prefab> <out slot> <in prefab> <in slot>` (script_wire.rs); the last
    /// field is the tool's itemid.
    Wire(String, i32, String, i32, i32),
    /// `drive <prefab> <ms> [buttons]` (script_ent.rs).
    Drive(String, u64, i32),
    /// `press <buttons> <ms> [mouse x] [mouse y]`: stands still with the `InputState` buttons held, that `mouseDelta` in every tick.
    Press(i32, u64, f32, f32),
    /// `wield <itemid>` · `mount <prefab>` · `dismount` · `kill <prefab>` (script_hold.rs).
    Wield(i32),
    /// `heldrpc <itemid> <Type.Method> [ms]`: a no-arg RPC on the wielded item's entity, then `ms` (0) idle (script_hold.rs).
    HeldRpc(i32, String, u64),
    /// `meet <n> [bots]`: the script's n-th barrier, passed once `bots` (default all) have reached it (script_need.rs).
    Meet(usize, Option<usize>),
    /// `flag <prefab> <mask> <0|1>`: the nearest one's `BaseEntity.Flags` bits are set or not, given 2 s (script_need.rs).
    Flag(String, i32, bool),
    Mount(String),
    Dismount,
    Ride(String, [f32; 3], u64, f32, Option<(f32, f32)>),
    Kill(String),
    /// `only <bot> <step…>`: the step for bot index `bot` only; the others skip it.
    Only(usize, Box<Step>),
}

fn num<T: std::str::FromStr>(s: Option<&str>, line: &str) -> std::result::Result<T, String> {
    s.and_then(|s| s.parse().ok()).ok_or_else(|| format!("bad number in script line: {line}"))
}

fn word(s: Option<&str>, line: &str) -> std::result::Result<String, String> {
    s.map(str::to_owned).ok_or_else(|| format!("missing word in script line: {line}"))
}

fn hex(s: &str, line: &str) -> std::result::Result<Vec<u8>, String> {
    let bad = || format!("bad hex in script line: {line}");
    if !s.len().is_multiple_of(2) {
        return Err(bad());
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2).ok_or_else(bad)?, 16).map_err(|_| bad())).collect()
}

pub fn parse(text: &str) -> std::result::Result<Vec<Step>, String> {
    let mut only = None;
    let mut steps = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(idx) = line.strip_prefix("as ") {
            only = Some(num(Some(idx.trim()), line)?);
            continue;
        }
        let step = parse_line(line)?;
        steps.push(match only {
            Some(idx) => Step::Only(idx, Box::new(step)),
            None => step,
        });
    }
    Ok(steps)
}

fn parse_line(line: &str) -> std::result::Result<Step, String> {
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let mut w = rest.split_whitespace();
    Ok({
        match verb {
            "only" => {
                let (idx, step) = rest.trim().split_once(' ').ok_or_else(|| format!("only needs a bot and a step: {line}"))?;
                Step::Only(num(Some(idx), line)?, Box::new(parse_line(step.trim())?))
            }
            "self" => Step::OnSelf(word(w.next(), line)?, w.map(str::to_owned).collect()),
            "heldargs" => Step::HeldArgs(num(w.next(), line)?, word(w.next(), line)?, w.map(str::to_owned).collect()),
            "shoot" => Step::Shoot(num(w.next(), line)?, (num(w.next(), line)?, num(w.next(), line)?), word(w.next(), line)?, w.next().map_or(Ok(0), |s| num(Some(s), line))?),
            "rpca" => Step::RpcArgs(word(w.next(), line)?, word(w.next(), line)?, w.map(str::to_owned).collect()),
            "say" if !rest.trim().is_empty() => Step::Say(rest.trim().to_owned()),
            "facing" => Step::Facing(word(w.next(), line)?),
            "voice" => Step::Voice(num(w.next(), line)?),
            "swipe" => Step::Swipe(num(w.next(), line)?, word(w.next(), line)?),
            "throw" => Step::Throw(num(w.next(), line)?, word(w.next(), line)?, w.next().map_or(Ok(1.0), |s| num(Some(s), line))?),
            "hurl" => Step::Hurl(num(w.next(), line)?, word(w.next(), line)?, num(w.next(), line)?),
            "swing" => {
                let (item, short, n) = (num(w.next(), line)?, word(w.next(), line)?, w.next().map_or(Ok(1), |s| num(Some(s), line))?);
                Step::Swing(item, short, n, script_ent::swing_aim(&w.collect::<Vec<_>>(), line)?)
            }
            "template" => Step::Template(Template::by_name(rest.trim()).ok_or_else(|| format!("unknown template: {line}"))?),
            "teleport" => Step::Teleport(num(w.next(), line)?, num(w.next(), line)?),
            "walk" => Step::Walk(num(w.next(), line)?, num(w.next(), line)?),
            "give" => Step::Give(num(w.next(), line)?, num(w.next(), line)?),
            "drop" => Step::Drop(num(w.next(), line)?, num(w.next(), line)?),
            "console" if !rest.trim().is_empty() => Step::Console(rest.trim().to_owned()),
            "box" => Step::PlaceBox,
            "open" => Step::Open,
            "place" => {
                let (item, prefab) = (num(w.next(), line)?, word(w.next(), line)?);
                let ahead = w.next().map_or(Ok(4.0), |s| num(Some(s), line))?;
                let at = match w.next() {
                    Some(x) => Some((num(Some(x), line)?, num(w.next(), line)?, w.next().map(|y| num(Some(y), line)).transpose()?)),
                    None => None,
                };
                Step::Place(item, prefab, ahead, at)
            }
            "deploy" => Step::Deploy(num(w.next(), line)?, word(w.next(), line)?),
            "hold" => Step::Hold(num(w.next(), line)?, num(w.next(), line)?),
            "onto" => Step::Onto(
                num(w.next(), line)?,
                word(w.next(), line)?,
                word(w.next(), line)?,
                super::script_deploy::Spot::parse(w.next(), line)?,
            ),
            "socket" => Step::Socket(num(w.next(), line)?, word(w.next(), line)?, word(w.next(), line)?, word(w.next(), line)?),
            "spawn" => {
                let prefab = word(w.next(), line)?;
                let ahead = w.next().map_or(Ok(4.0), |s| num(Some(s), line))?;
                let at = match w.next() {
                    Some(x) => Some((num(Some(x), line)?, num(w.next(), line)?)),
                    None => None,
                };
                Step::Spawn(prefab, ahead, at)
            }
            "flat" => Step::Flat(num(w.next(), line)?, num(w.next(), line)?, num(w.next(), line)?),
            "wet" => Step::Wet(
                word(w.next(), line)?,
                num(w.next(), line)?,
                num(w.next(), line)?,
                num(w.next(), line)?,
                w.next().map_or(Ok(6.0), |s| num(Some(s), line))?,
            ),
            "clear" => Step::Clear(num(w.next(), line)?),
            "animals" => Step::Animals(num(w.next(), line)?),
            "strict" => Step::Strict,
            "try" => Step::Try(Box::new(parse_line(rest.trim())?)),
            "stand" => Step::Stand(num(w.next(), line)?),
            "need" => Step::Need(word(w.next(), line)?, w.next().map_or(Ok(super::view::NEARBY), |s| num(Some(s), line))?),
            "lacks" => Step::Lacks(num(w.next(), line)?),
            "hurt" => {
                let (item, short, n) = (num(w.next(), line)?, word(w.next(), line)?, w.next().map_or(Ok(1), |s| num(Some(s), line))?);
                Step::Hurt(item, short, n, script_ent::swing_aim(&w.collect::<Vec<_>>(), line)?)
            }
            "beside" => Step::Beside(word(w.next(), line)?),
            "front" => Step::Front(word(w.next(), line)?, num(w.next(), line)?),
            "fill" | "fuel" => Step::Fill(word(w.next(), line)?, num(w.next(), line)?, w.next().map_or(Ok(0), |s| num(Some(s), line))?, w.next().map_or(Ok(-1), |s| num(Some(s), line))?, verb == "fuel"),
            "move" => Step::Move(num(w.next(), line)?, word(w.next(), line)?, w.next() == Some("loot")),
            "study" => Step::ItemCmd(num(w.next(), line)?, "study".to_owned()),
            "itemcmd" => Step::ItemCmd(num(w.next(), line)?, word(w.next(), line)?),
            "wake" => Step::Wake,
            "take" => Step::Take(word(w.next(), line)?, w.next().map_or(Ok(0), |s| num(Some(s), line))?),
            "rpc" => Step::Rpc(word(w.next(), line)?, word(w.next(), line)?, w.next().map_or(Ok(0), |s| num(Some(s), line))?),
            "drive" => Step::Drive(word(w.next(), line)?, num(w.next(), line)?, w.next().map_or(Ok(crate::movement::buttons::FORWARD), |s| num(Some(s), line))?),
            "ride" => {
                let prefab = word(w.next(), line)?;
                let at = [num(w.next(), line)?, num(w.next(), line)?, num(w.next(), line)?];
                let (ms, speed) = (num(w.next(), line)?, w.next().map_or(Ok(0.0), |s| num(Some(s), line))?);
                let off = w.next().map(|yaw| Ok::<_, String>((num(Some(yaw), line)?, num(w.next(), line)?))).transpose()?;
                Step::Ride(prefab, at, ms, speed, off)
            }
            "wield" => Step::Wield(num(w.next(), line)?),
            "heldrpc" => Step::HeldRpc(num(w.next(), line)?, word(w.next(), line)?, w.next().map_or(Ok(0), |s| num(Some(s), line))?),
            "press" => {
                let (buttons, ms) = (num(w.next(), line)?, num(w.next(), line)?);
                let mut mouse = || w.next().map_or(Ok(0.0), |s| num(Some(s), line));
                Step::Press(buttons, ms, mouse()?, mouse()?)
            }
            "meet" => Step::Meet(num(w.next(), line)?, w.next().map(|s| num(Some(s), line)).transpose()?),
            "flag" => Step::Flag(word(w.next(), line)?, num(w.next(), line)?, word(w.next(), line)? == "1"),
            "mount" => Step::Mount(word(w.next(), line)?),
            "dismount" => Step::Dismount,
            "kill" => Step::Kill(word(w.next(), line)?),
            "wire" | "hose" | "pipe" => Step::Wire(word(w.next(), line)?, num(w.next(), line)?, word(w.next(), line)?, num(w.next(), line)?, super::script_wire::tool(verb)),
            "rpcs" => {
                let (prefab, method) = (word(w.next(), line)?, word(w.next(), line)?);
                let texts: Vec<String> = w.map(|t| if t == "\"\"" { String::new() } else { t.to_owned() }).collect();
                if texts.is_empty() {
                    return Err(format!("missing word in script line: {line}"));
                }
                Step::RpcStr(prefab, method, texts)
            }
            "rpci" => Step::RpcInt(word(w.next(), line)?, word(w.next(), line)?, num(w.next(), line)?, w.next().map(|b| b == "1")),
            "rpcb" => Step::RpcBool(word(w.next(), line)?, word(w.next(), line)?, word(w.next(), line)? == "1"),
            "rpcx" => Step::RpcRaw(word(w.next(), line)?, word(w.next(), line)?, hex(&word(w.next(), line)?, line)?),
            "rpch" => Step::RpcHeld(num(w.next(), line)?, word(w.next(), line)?, word(w.next(), line)?, hex(&word(w.next(), line)?, line)?),
            "wait" => Step::Wait(num(w.next(), line)?),
            "joined" => Step::Joined(w.next().map_or(Ok(60_000), |s| num(Some(s), line))?),
            "god" => Step::God,
            _ => return Err(format!("unknown script line: {line}")),
        }
    })
}

pub fn load(path: &Path) -> Result<Vec<Step>> {
    let text = std::fs::read_to_string(path).map_err(|e| ClientError::Protocol(format!("{}: {e}", path.display())))?;
    parse(&text).map_err(|e| ClientError::Protocol(format!("{}: {e}", path.display())))
}

async fn run_step(bot: &mut Bot, step: &Step) -> Result<()> {
    match step {
        Step::Template(t) => t.run(bot).await,
        Step::Teleport(x, z) => bot.teleport(*x, 0.0, *z).await.map(drop),
        Step::Walk(x, z) => bot.walk_step(*x, *z).await,
        Step::Give(id, n) => script_need::give(bot, *id, *n).await,
        Step::Drop(id, n) => {
            let Some(h) = bot.view().item(*id) else {
                warn!("script: drop {id}: not in the inventory");
                return Ok(());
            };
            let (item, amount) = (h.uid, (*n).min(h.amount));
            let own = bot.view().own_id;
            let args = json!([item, "drop", amount]);
            bot.intent("setup", "PlayerInventory.ItemCmd", args, own, 600, |c| c.act(crate::action::Action::Drop { item, amount }))
                .await
                .map(drop)
        }
        Step::Console(line) => {
            let name = line.split(' ').next().unwrap_or(line);
            bot.intent("console", name, json!(line), 0, 1500, |c| c.console(line)).await.map(drop)
        }
        Step::PlaceBox => bot.place_box().await.map(drop),
        Step::Open => super::script_loot::open_nearest(bot).await,
        Step::Place(item, prefab, ahead, at) => script_ent::place(bot, *item, prefab, *ahead, *at).await,
        Step::Socket(item, prefab, target, socket) => script_ent::place_socket(bot, *item, prefab, (target, socket)).await,
        Step::Deploy(item, target) => super::script_deploy::deploy(bot, *item, target).await,
        Step::Hold(item, ms) => super::script_deploy::hold(bot, *item, *ms).await,
        Step::Onto(item, prefab, target, dist) => super::script_deploy::onto(bot, *item, prefab, target, *dist).await,
        Step::Spawn(prefab, ahead, at) => script_ent::spawn(bot, prefab, *ahead, *at).await,
        Step::Flat(x, z, r) => script_ent::teleport_flat(bot, *x, *z, *r).await,
        Step::Wet(prefab, x, z, r, dry) => script_ent::spawn_wet(bot, prefab, *x, *z, *r, *dry).await,
        Step::Clear(radius) => script_ent::clear(bot, *radius).await,
        Step::Animals(radius) => script_need::kill_animals(bot, *radius).await,
        Step::Need(prefab, within) => script_need::need(bot, prefab, *within).await,
        Step::Lacks(item) => script_need::lacks(bot, *item).await,
        Step::Hurt(item, prefab, n, how) => script_need::hurt(bot, *item, prefab, *n, how).await,
        Step::Beside(prefab) => script_ent::beside(bot, prefab).await,
        Step::Front(prefab, d) => script_ent::front(bot, prefab, *d).await,
        Step::Fill(prefab, item, n, slot, fuel) => script_ent::fill(bot, prefab, *item, *n, *slot, *fuel).await,
        Step::Take(prefab, n) => super::script_loot::take(bot, prefab, *n).await,
        Step::Move(item, to, from_loot) => super::script_move::run(bot, *item, to, *from_loot).await,
        Step::ItemCmd(item, command) => super::script_move::item_cmd(bot, *item, command).await,
        Step::Wake => bot.wake().await,
        Step::OnSelf(method, args) => super::script_self::rpc(bot, method, args).await,
        Step::HeldArgs(item, method, args) => super::script_self::held(bot, *item, method, args).await,
        Step::Shoot(weapon, ammo, prefab, bone) => super::script_self::shoot(bot, *weapon, *ammo, prefab, *bone).await,
        Step::RpcArgs(prefab, method, args) => super::script_self::on_prefab(bot, prefab, method, args).await,
        Step::Say(line) => super::script_self::say(bot, line).await,
        Step::Facing(prefab) => super::script_self::facing(bot, prefab).await,
        Step::Rpc(prefab, method, id) => script_ent::rpc(bot, prefab, method, *id, RpcArg::None).await,
        Step::RpcStr(prefab, method, text) => script_ent::rpc(bot, prefab, method, 0, RpcArg::Strs(text)).await,
        Step::RpcInt(prefab, method, arg, b) => script_ent::rpc(bot, prefab, method, 0, RpcArg::Int(*arg, *b)).await,
        Step::RpcBool(prefab, method, b) => script_ent::rpc(bot, prefab, method, 0, RpcArg::Bool(*b)).await,
        Step::RpcRaw(prefab, method, bytes) => script_ent::rpc(bot, prefab, method, 0, RpcArg::Raw(bytes)).await,
        Step::RpcHeld(item, method, target, bytes) => super::script_hold::rpc_held(bot, *item, method, target, bytes).await,
        Step::Wait(ms) => bot.idle(*ms).await,
        Step::Joined(ms) => wait_joined(bot, *ms).await,
        Step::Stand(m) => {
            bot.stand = *m;
            Ok(())
        }
        Step::God | Step::Strict => Ok(()),
        Step::Voice(n) => {
            let data: Vec<u8> = (0..*n).map(|i| i as u8).collect();
            let mut w = rsf_net::NetWriter::new(rsf_net::MessageType::VoiceData);
            w.bytes_with_size(&data);
            let packet = w.finish();
            bot.intent("script", "VoiceData", json!({"bytes": n}), 0, 900, |c| c.send_packet(packet)).await.map(drop)
        }
        Step::Swing(item, prefab, n, how) => script_ent::swing(bot, *item, prefab, *n, how).await,
        Step::Swipe(item, prefab) => script_ent::swipe(bot, *item, prefab).await,
        Step::Throw(item, prefab, scale) => super::script_throw::throw(bot, *item, prefab, *scale).await,
        Step::Hurl(item, prefab, speed) => super::script_throw::hurl(bot, *item, prefab, *speed).await,
        Step::Wire(o, ok, i, ik, tool) => super::script_wire::wire(bot, (o, *ok), (i, *ik), *tool).await,
        Step::Press(buttons, ms, x, y) => super::script_hold::press(bot, *buttons, *ms, (*x, *y)).await,
        Step::Drive(prefab, ms, buttons) => script_ent::drive(bot, prefab, *ms, *buttons).await,
        Step::Ride(prefab, at, ms, speed, off) => super::script_ride::ride(bot, prefab, *at, *ms, *speed, *off).await,
        Step::Wield(item) => super::script_hold::wield(bot, *item).await,
        Step::HeldRpc(item, method, ms) => super::script_hold::held(bot, *item, method, *ms).await,
        Step::Meet(n, bots) => script_need::meet(bot, *n, *bots).await,
        Step::Flag(prefab, mask, set) => script_need::flag(bot, prefab, *mask, *set).await,
        Step::Mount(prefab) => super::script_hold::mount(bot, prefab).await,
        Step::Dismount => super::script_hold::dismount(bot).await,
        Step::Kill(prefab) => super::script_hold::kill(bot, prefab).await,
        Step::Only(idx, step) if *idx == bot.idx => Box::pin(run_step(bot, step)).await,
        Step::Try(step) => Box::pin(run_step(bot, step)).await,
        Step::Only(..) => Ok(()),
    }
}

fn tried(step: &Step) -> bool {
    match step {
        Step::Try(_) => true,
        Step::Only(_, inner) => tried(inner),
        _ => false,
    }
}

async fn wait_joined(bot: &mut Bot, ms: u64) -> Result<()> {
    let (total, until) = (bot.sh.cfg.total(), Instant::now() + std::time::Duration::from_millis(ms));
    while bot.sh.joins_done.get() < total {
        if Instant::now() >= until {
            bot.note("script", "joined", json!(total), &Outcome::failed(format!("{} of {total} joined", bot.sh.joins_done.get())));
            return Ok(());
        }
        bot.idle(100).await?;
    }
    Ok(())
}

/// Entities in view now with a net id past `newest` (vanilla allocates ids in order, so they
/// were spawned since), minus players and NPCs.
fn placed(bot: &Bot, newest: u64) -> Vec<u64> {
    let t = &bot.sh.truth;
    bot.view()
        .near
        .iter()
        .filter(|n| n.parent == 0 && n.player.is_none() && n.id > newest)
        .filter(|n| !NOT_PLACED.iter().any(|c| t.is(n.prefab, c)))
        .map(|n| n.id)
        .collect()
}

/// Joins (kit, rally), runs `steps` in order until done or `deadline`, leaves alive.
pub async fn run_bot(mut bot: Bot, steps: std::rc::Rc<Vec<Step>>, out: Option<std::path::PathBuf>, deadline: Instant) {
    let joined = scenario::join(&mut bot).await;
    bot.sh.joins_done.set(bot.sh.joins_done.get() + 1);
    if let Err(e) = joined {
        bot.note("setup", "join", Value::Null, &Outcome::failed(e.to_string()));
        return;
    }
    // The rally's snapshots arrive after the teleport: the threshold must see them.
    if let Err(e) = bot.idle(SETTLE_MS).await {
        warn!(bot = bot.idx, "settle: {e}");
    }
    let newest = bot.view().near.iter().map(|n| n.id).max().unwrap_or(0);
    let mut strict = false;
    for (i, step) in steps.iter().enumerate() {
        if Instant::now() >= deadline || !bot.connected() {
            warn!(bot = bot.idx, step = i, "script stopped early");
            break;
        }
        bot.note("script", &format!("{step:?}"), json!(i), &Outcome::default());
        strict |= matches!(step, Step::Strict);
        bot.missed = None;
        if let Err(e) = run_step(&mut bot, step).await {
            bot.note("script", "step failed", json!(i), &Outcome::failed(e.to_string()));
            bot.missed = Some(e.to_string());
        }
        if let Some(why) = bot.missed.take().filter(|_| strict) {
            if tried(step) {
                let failed = format!("SCRIPT STEP FAILED at step {i} {step:?}: {why}");
                warn!(bot = bot.idx, "{failed}");
                bot.note("script", "tried", json!(i), &Outcome::failed(failed));
                continue;
            }
            let stop = format!("SCRIPT STOPPED at step {i} {step:?}: {why}");
            warn!(bot = bot.idx, "{stop}");
            bot.note("script", "stopped", json!(i), &Outcome::failed(stop));
            break;
        }
    }
    if let Some(dir) = out {
        let ids = placed(&bot, newest);
        _ = std::fs::write(dir.join(format!("placed-{}.json", bot.idx)), json!(ids).to_string());
    }
    scenario::leave(&mut bot).await;
}
