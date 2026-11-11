//! `replay randdiff <det-rand.jsonl | det run dir> <ours randlog> [--offset N] [--frames N]`:
//! vanilla's frame-clock draw census (tools/tap RSF_DET_RANDLOG, research/determinism-spike.md)
//! against ours under `+rsf.lockstep`, frame by frame: the first frame whose draw sites differ and
//! the first site vanilla draws there that ours lacks, then per site vanilla's and ours' draw
//! totals. Ours' frame = vanilla's + `--offset` (default 1: ours' first step is frame 1).
//!
//! The census logs a call after its callees, with the state before and after it: each draw goes
//! to the innermost record whose span holds it. A record whose `s0` is not reachable from the
//! stream so far (InitState at the start frame) begins a new segment.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use rsf_server::rand::UnityRandom;
use serde::Deserialize;

#[derive(Deserialize)]
struct DetRec {
    f: i64,
    site: String,
    s0: [u32; 4],
    s1: [u32; 4],
}

/// How far ahead a record's state is searched for before it starts a new segment.
const REACH: usize = 1 << 16;

/// Vanilla's draws in stream order: (frame, site).
fn vanilla_draws(path: &Path) -> Result<Vec<(i64, String)>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut st = Stream { pos: HashMap::new(), head: UnityRandom::from_state([0; 4]), at: 0 };
    let mut slots: Vec<Option<(i64, String)>> = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| l.contains("\"site\"")) {
        let r: DetRec = serde_json::from_str(line).map_err(|e| format!("{}:{}: {e}", path.display(), n + 1))?;
        let p0 = match st.locate(r.s0) {
            Some(p) => p,
            None => {
                st = Stream { pos: HashMap::from([(r.s0, st.at + 1)]), head: UnityRandom::from_state(r.s0), at: st.at + 1 };
                st.at
            }
        };
        let Some(p1) = st.locate(r.s1) else { continue };
        if slots.len() < p1 {
            slots.resize(p1, None);
        }
        for s in &mut slots[p0.min(p1)..p1] {
            s.get_or_insert_with(|| (r.f, r.site.clone()));
        }
    }
    Ok(slots.into_iter().flatten().collect())
}

/// Every state the generator passed through, by position; `head` is the furthest, at `at`.
struct Stream {
    pos: HashMap<[u32; 4], usize>,
    head: UnityRandom,
    at: usize,
}

impl Stream {
    /// The position of `s`, walking the head forward up to REACH draws.
    fn locate(&mut self, s: [u32; 4]) -> Option<usize> {
        if let Some(&p) = self.pos.get(&s) {
            return Some(p);
        }
        let (mut g, mut at) = (self.head, self.at);
        for _ in 0..REACH {
            g.next_u32();
            at += 1;
            if g.s == s {
                // only a found walk is kept: a miss must not move the head
                let mut h = self.head;
                for p in self.at + 1..=at {
                    h.next_u32();
                    self.pos.insert(h.s, p);
                }
                (self.head, self.at) = (g, at);
                return Some(at);
            }
        }
        None
    }
}

type Frames = BTreeMap<i64, Vec<String>>;

pub fn diff(vanilla: &Path, ours: &super::Log, offset: i64, frames: i64) -> Result<(String, serde_json::Value, bool), String> {
    let mut v: Frames = BTreeMap::new();
    for (f, site) in vanilla_draws(vanilla)? {
        v.entry(f).or_default().push(site);
    }
    let mut o: Frames = BTreeMap::new();
    for r in &ours.recs {
        let f = r.frame.unwrap_or(0) as i64 - offset;
        o.entry(f).or_default().extend(std::iter::repeat_n(r.site.clone(), r.n.unwrap_or(1) as usize));
    }
    let last = v.keys().chain(o.keys()).copied().max().unwrap_or(0).min(frames);
    let mut text = String::new();
    let mut first = serde_json::Value::Null;
    let (mut vt, mut ot): (BTreeMap<&str, u64>, BTreeMap<&str, u64>) = Default::default();
    for f in 0..=last {
        let (a, b) = (v.get(&f).map_or(&[][..], Vec::as_slice), o.get(&f).map_or(&[][..], Vec::as_slice));
        a.iter().for_each(|s| *vt.entry(s).or_default() += 1);
        b.iter().for_each(|s| *ot.entry(s).or_default() += 1);
        if first.is_null() && a != b {
            let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let missing = a.iter().find(|s| a.iter().filter(|x| x == s).count() > b.iter().filter(|x| x == s).count());
            text += &format!("first parting: vanilla frame {f}, draw {i} of {} (ours {}): vanilla {} / ours {}\n", a.len(), b.len(),
                a.get(i).map_or("-", String::as_str), b.get(i).map_or("-", String::as_str));
            text += &format!("first site ours lacks there: {}\n", missing.map_or("-", String::as_str));
            first = serde_json::json!({ "frame": f, "draw": i, "vanilla": a.get(i), "ours": b.get(i), "missing": missing });
        }
    }
    if first.is_null() {
        text += &format!("frames 0..={last}: identical draw sites\n");
    }
    let mut sites: Vec<(&str, u64, u64)> = vt.keys().chain(ot.keys()).map(|s| (*s, vt.get(s).copied().unwrap_or(0), ot.get(s).copied().unwrap_or(0))).collect();
    sites.sort_unstable();
    sites.dedup();
    sites.sort_by_key(|(_, a, b)| std::cmp::Reverse(a.abs_diff(*b)));
    text += "site draws (vanilla / ours), largest gap first:\n";
    for (s, a, b) in sites.iter().take(25).filter(|(_, a, b)| a != b) {
        text += &format!("  {a:>8} {b:>8}  {s}\n");
    }
    let clean = first.is_null();
    let json = serde_json::json!({ "first": first, "sites": sites.iter().map(|(s, a, b)| serde_json::json!([s, a, b])).collect::<Vec<_>>() });
    Ok((text, json, clean))
}
