//! The census's second source: tools/tap RandTap's `rand.jsonl` beside det-rand.jsonl, one line per
//! call at every site it patches, in call order (a call logs after its callees), full
//! `Outer+Inner` names. det-rand's records are among those calls, so they match in order
//! ([`refine`]), and a call det-rand lacks at a site it never hooks (State_PlayRandomAnimation's
//! `GetRandom`) takes its draws from the enclosing record (or adds them, `unspanned`, where none
//! holds them) in the frame whose record holds their state, else the next match's. Keys are `crate::rand::short_site`'s.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Deserialize;

use super::census::{DO_TICK, Draw, Rec};
use crate::rand::{UnityRandom, short_site as short};

/// Calls only det-rand hooks: frame wrappers and outer calls whose draws rand.jsonl logs under
/// the callees. Their records match nothing; [`refine`] asserts rand.jsonl never names them.
const DET_ONLY_SITES: [&str; 5] = ["ServerMgr.Update", "ServerMgr.FixedUpdate", DO_TICK, "HotAirBalloon.FixedUpdate", "ServerProjectile.FixedUpdate"];

/// The longest extra call walked (a single state body's draws).
const CALL_REACH: usize = 1 << 12;

#[derive(Deserialize)]
struct Row {
    site: Option<String>,
    s0: [u32; 4],
    s1: [u32; 4],
    #[serde(default)]
    ent: u64,
}

/// The states a call's draws started from, `s0` up to `s1` (none past `reach`: a reseed).
pub(super) fn walk_to(s0: [u32; 4], s1: [u32; 4], reach: usize) -> Vec<[u32; 4]> {
    let mut g = UnityRandom::from_state(s0);
    let mut n = 0;
    while g.s != s1 {
        if n == reach {
            return Vec::new();
        }
        n += 1;
        g.next_u32();
    }
    let mut g = UnityRandom::from_state(s0);
    (0..n)
        .map(|_| {
            let s = g.s;
            g.next_u32();
            s
        })
        .collect()
}

/// What [`refine`] did, for the caller's log.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Refined {
    /// det records at sites rand.jsonl never logs (DET_ONLY_SITES, curated or unpatched sites).
    pub gaps: usize,
    pub rekeyed: usize,
    pub unspanned: usize,
}

/// `draws` (each with its owning record in `owners`, in stream order) refined by `dir`'s
/// rand.jsonl, then ordered by frame; Ok(None) without one. Err when a record at a site
/// rand.jsonl logs matches no call of it.
pub(super) fn refine(dir: &Path, recs: &[(Rec, Vec<[u32; 4]>)], draws: &mut Vec<Draw>, owners: &mut Vec<Option<usize>>) -> Result<Option<Refined>, String> {
    let file = dir.join("rand.jsonl");
    let Ok(text) = std::fs::read_to_string(&file) else { return Ok(None) };
    let rows: Vec<(usize, Row)> = text
        .lines()
        .filter(|l| l.contains("\"s1\""))
        .filter_map(|l| serde_json::from_str::<Row>(l).ok())
        .filter(|r| r.site.is_some())
        .enumerate()
        .collect();
    let site = |k: usize| rows[k].1.site.as_deref().unwrap_or_default();
    let logged: HashSet<&str> = rows.iter().map(|(k, _)| site(*k)).collect();
    if let Some(s) = DET_ONLY_SITES.iter().find(|s| logged.contains(*s)) {
        return Err(format!("{}: logs {s}, a det-only site", file.display()));
    }
    let inner: HashSet<&str> = logged.iter().map(|s| short(s)).collect();
    let mut occ: HashMap<([u32; 4], [u32; 4]), Vec<usize>> = HashMap::new();
    for (k, r) in &rows {
        occ.entry((r.s0, r.s1)).or_default().push(*k);
    }
    // in order: the first unused call at or after the cursor, else (logged after its callees,
    // as the opening frame's record is) the last unused one before it
    let (mut at, mut used, mut cur) = (vec![None; rows.len()], vec![false; rows.len()], 0);
    let (mut out, mut missing) = (Refined::default(), Vec::new());
    for (i, (r, _)) in recs.iter().enumerate() {
        if DET_ONLY_SITES.contains(&r.site.as_str()) || !inner.contains(short(&r.site)) {
            out.gaps += 1;
            continue;
        }
        let cand: Vec<usize> = occ.get(&(r.s0, r.s1)).into_iter().flatten().copied().filter(|&k| !used[k] && short(site(k)) == short(&r.site)).collect();
        let Some(k) = cand.iter().copied().find(|&k| k >= cur).or_else(|| cand.iter().copied().rev().find(|&k| k < cur)) else {
            missing.push(i);
            continue;
        };
        (used[k], at[k], cur) = (true, Some(i), cur.max(k + 1));
    }
    if let Some(&i) = missing.first() {
        let r = &recs[i].0;
        return Err(format!("{}: {} det records at logged sites match no call (first: f{} {})", file.display(), missing.len(), r.f, r.site));
    }
    let mut order: Vec<i64> = (0..draws.len() as i64).map(|j| 2 * j + 2).collect();
    extra_calls(recs, &rows, &at, draws, owners, &mut order, &mut out);
    let mut ix: Vec<usize> = (0..draws.len()).collect();
    ix.sort_by_key(|&j| (draws[j].f, order[j]));
    *draws = ix.iter().map(|&j| draws[j].clone()).collect();
    *owners = ix.iter().map(|&j| owners[j]).collect();
    Ok(Some(out))
}

/// The calls det-rand lacks, at sites it never hooks, from the window's opening on; an added
/// draw's `order` puts it after the last draw of the record matched before its call.
fn extra_calls(recs: &[(Rec, Vec<[u32; 4]>)], rows: &[(usize, Row)], at: &[Option<usize>], draws: &mut Vec<Draw>, owners: &mut Vec<Option<usize>>, order: &mut Vec<i64>, out: &mut Refined) {
    let Some(first) = at.iter().position(Option::is_some) else { return };
    let Some((open, _)) = recs.first() else { return };
    // the opening frame's record logs after its callees: its calls run from its s0's last call before the first match
    let start = (0..first).rev().find(|&k| rows[k].1.s0 == open.s0).unwrap_or(first);
    let mut next_f = vec![None; rows.len()];
    let mut f = None;
    for k in (0..rows.len()).rev() {
        if let Some(i) = at[k] {
            f = Some(recs[i].0.f);
        }
        next_f[k] = if (start..first).contains(&k) { Some(open.f) } else { f };
    }
    let hooked: HashSet<String> = recs.iter().map(|(r, _)| short(&r.site).to_owned()).chain(draws.iter().map(|d| d.site.clone())).collect();
    let mut last_draw: Vec<Option<usize>> = vec![None; recs.len()];
    for (j, o) in owners.iter().enumerate() {
        if let Some(o) = *o {
            last_draw[o] = Some(j);
        }
    }
    let mut index: HashMap<(i64, [u32; 4]), usize> = HashMap::new();
    for (j, d) in draws.iter().enumerate() {
        index.entry((d.f, d.s0)).or_insert(j);
    }
    let mut anchor = 0i64;
    let mut added: Vec<(Draw, i64)> = Vec::new();
    let mut last_f = i64::MAX;
    for (k, (_, row)) in rows.iter().enumerate() {
        if let Some(i) = at[k] {
            last_f = recs[i].0.f;
            if let Some(j) = last_draw[i] {
                anchor = 2 * j as i64 + 3;
            }
        }
        let name = short(row.site.as_deref().unwrap_or_default());
        let Some(next) = next_f[k].filter(|_| k >= start && at[k].is_none() && !hooked.contains(name) && !name.starts_with("DoTick/")) else { continue };
        // a frame's last call runs before the next match's frame: the one whose record holds its state
        let f = (last_f.min(next)..=next).rev().find(|&f| index.contains_key(&(f, row.s0))).unwrap_or(next);
        let w = walk_to(row.s0, row.s1, CALL_REACH);
        for s in &w {
            match index.get(&(f, *s)) {
                Some(&j) => {
                    let inside = owners[j].is_some_and(|o| w.len() < recs[o].1.len());
                    if inside && draws[j].site != name {
                        (draws[j].site, draws[j].key, owners[j]) = (name.to_owned(), name.to_owned(), None);
                        if row.ent != 0 {
                            draws[j].ent = row.ent;
                        }
                        out.rekeyed += 1;
                    }
                }
                None => {
                    added.push((Draw { f, site: name.to_owned(), key: name.to_owned(), s0: *s, ent: row.ent, unspanned: true }, anchor));
                    out.unspanned += 1;
                }
            }
        }
    }
    for (d, a) in added {
        draws.push(d);
        owners.push(None);
        order.push(a);
    }
}
