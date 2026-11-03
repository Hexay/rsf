//! Surface RPCs with mutated input, at targets the catalog finds (made ready as a valid call
//! would be: item held, seated, in reach): edge arguments, corrupted bytes, trailing or missing
//! bytes, a wrong target, a burst past the rate guard.

use rsf_net::junk::{JunkRng, mutate};
use serde_json::json;

use super::super::agent::Bot;
use super::super::args::{Ctx, Encoded, generate, generate_with};
use super::super::catalog::{self, Choice};
use super::super::observe::Outcome;
use super::super::precond;
use super::super::rng::Rng;
use super::super::surface::{RpcEntry, is_melee};
use super::super::view::Near;
use super::edge::{self, IdKind, Pools};
use crate::error::Result;

/// Copies sent beyond the entry's `CallsPerSecond` guard (or this many without one).
const BURST: usize = 8;

pub async fn run(bot: &mut Bot, r: &mut Rng, seed: u64) -> Result<()> {
    let v = bot.view();
    let surface = &bot.sh.surface;
    let cands: Vec<(usize, Vec<Near>)> = catalog::candidates(&bot.sh, &v, bot.idx)
        .into_iter()
        .filter_map(|c| match c.choice {
            Choice::Rpc { entry, targets } => Some((entry, targets)),
            _ => None,
        })
        // The replay decodes PlayerAttack args to remap their ids: junk there is a replay error.
        .filter(|(i, _)| !surface.rpcs[*i].proto.as_deref().is_some_and(is_melee))
        .collect();
    let Some((entry, targets)) = r.pick(&cands).cloned() else {
        bot.note("mutate", "rpc", json!({"seed": seed}), &Outcome::failed("no rpc target"));
        return Ok(());
    };
    let e = bot.sh.surface.rpcs[entry].clone();
    let Some(t) = r.pick(&targets).cloned() else { return Ok(()) };
    let Some(ready) = catalog::prepare(bot, &e, &t).await? else { return Ok(()) };
    let res = mutated(bot, r, seed, &e, &t).await;
    if let Some(s) = ready.seat {
        precond::dismount_from(bot, s).await?;
    }
    res
}

/// Valid arguments with one or more replaced by edge values (at least one, when there are any).
fn edge_args(e: &RpcEntry, cx: &Ctx, r: &mut Rng, pools: &Pools) -> Encoded {
    let forced = r.below(e.args.len());
    let mut i = 0;
    let enc = generate_with(e, cx, r, |enc, read, r| {
        let force = i == forced;
        i += 1;
        (force || r.chance(0.3)) && edge::arg(enc, read, r, pools)
    });
    enc.unwrap_or_else(|| {
        let mut j = Encoded { bytes: Vec::new(), json: Vec::new() };
        let n = r.below(24);
        j.raw(&r.bytes(n), json!("raw junk"));
        j
    })
}

/// Another target than `t`: a wrong id, a nearby entity of any class, or us.
fn wrong_target(r: &mut Rng, pools: &Pools, t: &Near) -> (u64, String) {
    match r.below(3) {
        0 => {
            let (id, note) = edge::wrong_id(r, pools, IdKind::Entity);
            (id, note.to_owned())
        }
        1 => {
            let others: Vec<u64> = pools.entities.iter().copied().filter(|id| *id != t.id).collect();
            r.pick(&others).map_or((pools.unknown, "unknown".into()), |id| (*id, "other-entity".into()))
        }
        _ => (pools.own, "own-player".into()),
    }
}

async fn mutated(bot: &mut Bot, r: &mut Rng, seed: u64, e: &RpcEntry, t: &Near) -> Result<()> {
    let v = bot.view();
    let pools = Pools::of(&v, &bot.board().borrow().gone);
    let cx = Ctx { view: &v, target: Some(t), aim: Some(t), aim_pose: None };
    let valid = generate(e, &cx, r);
    let mut target = t.id;
    let mut copies = 1;
    let mode = r.below(10);
    let (label, enc) = match (mode, valid) {
        (0..=3, _) if !e.args.is_empty() => ("edge-args".to_owned(), edge_args(e, &cx, r, &pools)),
        (4..=5, Some(mut enc)) if !enc.bytes.is_empty() => {
            let m = mutate(r, &mut enc.bytes, 0, None);
            (format!("bytes:{m}"), enc)
        }
        (6, Some(mut enc)) if !enc.bytes.is_empty() => {
            let n = 1 + r.below(enc.bytes.len());
            enc.bytes.truncate(enc.bytes.len() - n);
            (format!("truncate:{n}"), enc)
        }
        (7, Some(enc)) => {
            let (id, note) = wrong_target(r, &pools, t);
            target = id;
            (format!("target:{note}"), enc)
        }
        (8, Some(enc)) => {
            copies = e.guard("CallsPerSecond").map_or(BURST, |n| n as usize + 3);
            (format!("burst:{copies}"), enc)
        }
        (_, Some(mut enc)) => {
            let n = 1 + r.below(16);
            enc.bytes.extend(r.bytes(n));
            (format!("trailing:{n}"), enc)
        }
        (_, None) => ("edge-args".to_owned(), edge_args(e, &cx, r, &pools)),
    };
    let (id, bytes) = (e.id, enc.bytes);
    let detail = json!({"target": target, "args": enc.json, "hex": super::hex(&bytes)});
    super::send(bot, (seed, &label), &e.key(), detail, target, |c| {
        (0..copies).try_for_each(|_| c.rpc(target, id, bytes.clone()))
    })
    .await
    .map(drop)
}
