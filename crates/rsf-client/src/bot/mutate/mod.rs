//! The `mutate` scenario: differential fuzzing (docs/net/BOTFARM-RUN.md § Mutate). Surface RPCs,
//! console commands, inventory RPCs, ticks and raw messages go to vanilla with edge-case or
//! corrupted input, some from a dead, wounded or seated player; the window's replay diffs ours.
//! Every action draws its own seed from the bot's stream and logs it on its intent line (kind
//! `mutate`, `{"seed", "mut", …}`), so one line replays with `Rng::for_bot(seed, 0)`. A kick is
//! on that line's outcome; the bot rejoins and goes on.

mod console;
mod edge;
mod rpc;
mod state;
mod wire;

use serde_json::{Value, json};
use tracing::warn;

use super::agent::Bot;
use super::observe::Outcome;
use super::rng::Rng;
use super::view::View;
use crate::client::Client;
use crate::error::Result;

/// Actions per template run.
const ACTIONS: usize = 6;
/// Rejoins per template run before it gives the bot back to the scenario loop.
const MAX_REJOINS: u32 = 3;
/// Past this from the rally (an edge `teleportpos`, a junk tick) the bot is brought back, m.
const STRAY: f32 = 40.0;
/// Remembered vanished ids per group.
const GONE_CAP: usize = 32;

#[derive(Debug, Clone, Copy)]
enum Kind {
    Rpc,
    Console,
    Item,
    Tick,
    Message,
    State,
}

const KINDS: [(Kind, f32); 6] = [
    (Kind::Rpc, 0.45),
    (Kind::Console, 0.18),
    (Kind::Item, 0.12),
    (Kind::Tick, 0.08),
    (Kind::Message, 0.05),
    (Kind::State, 0.12),
];

pub async fn run(bot: &mut Bot) -> Result<()> {
    let before = bot.view();
    let mut rejoins = 0;
    for _ in 0..ACTIONS {
        if !bot.connected() {
            if rejoins == MAX_REJOINS {
                break;
            }
            rejoins += 1;
            if let Err(e) = super::scenario::join(bot).await {
                bot.note("setup", "join", Value::Null, &Outcome::failed(e.to_string()));
                continue;
            }
        }
        let seed = bot.rng.next_u64();
        let weights: Vec<f32> = KINDS.iter().map(|k| k.1).collect();
        let kind = KINDS[bot.rng.weighted(&weights).unwrap_or(0)].0;
        if let Err(e) = one(bot, kind, seed).await {
            warn!(bot = bot.idx, ?kind, seed, "mutate: {e}");
        }
        if bot.connected() {
            home(bot).await?;
        }
    }
    remember_gone(bot, &before);
    Ok(())
}

/// One action of `kind`, its choices drawn from `seed` alone.
async fn one(bot: &mut Bot, kind: Kind, seed: u64) -> Result<()> {
    let mut r = Rng::for_bot(seed, 0);
    match kind {
        Kind::Rpc => rpc::run(bot, &mut r, seed).await,
        Kind::Console => console::run(bot, &mut r, seed).await,
        Kind::Item => wire::item(bot, &mut r, seed).await,
        Kind::Tick => wire::tick(bot, &mut r, seed).await,
        Kind::Message => wire::message(bot, &mut r, seed).await,
        Kind::State => state::run(bot, &mut r, seed).await,
    }
}

/// One logged send: kind `mutate`, `action` = the surface key, args = `{seed, mut, …detail}`.
async fn send(
    bot: &mut Bot,
    (seed, label): (u64, &str),
    action: &str,
    mut detail: Value,
    target: u64,
    f: impl FnOnce(&mut Client) -> Result<()>,
) -> Result<Outcome> {
    if let Value::Object(m) = &mut detail {
        m.insert("seed".into(), json!(seed));
        m.insert("mut".into(), json!(label));
    }
    bot.intent("mutate", action, detail, target, 900, f).await
}

/// `b` for the log: hex when short, else its length.
fn hex(b: &[u8]) -> Value {
    if b.len() > 64 {
        return json!(format!("{} bytes", b.len()));
    }
    json!(b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

/// Back to the rally when an action sent us far off (or under the map).
async fn home(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    let Some(r) = bot.board().borrow().rally.clone() else { return Ok(()) };
    let off = (v.pos.x - r.x).hypot(v.pos.z - r.z) > STRAY || !v.pos.y.is_finite() || (v.pos.y - r.y).abs() > STRAY;
    if off && !v.dead {
        bot.teleport(r.x + 2.0, r.y, r.z + 2.0).await?;
    }
    Ok(())
}

/// Ids that were within 20 m before the run and are gone now: likely destroyed.
fn remember_gone(bot: &Bot, before: &View) {
    let now = bot.view();
    if now.own_id == 0 {
        return;
    }
    let gone = before
        .near
        .iter()
        .filter(|n| n.dist < 20.0 && n.player.is_none() && !now.near.iter().any(|m| m.id == n.id))
        .map(|n| n.id);
    let mut b = bot.board().borrow_mut();
    b.gone.extend(gone);
    let over = b.gone.len().saturating_sub(GONE_CAP);
    b.gone.drain(..over);
}

#[cfg(test)]
#[path = "../../tests/mutate.rs"]
mod tests;
