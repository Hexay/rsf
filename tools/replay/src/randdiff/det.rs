//! `replay randdiff <det-rand.jsonl | det run dir> <ours randlog> [--offset N] [--frames N]`:
//! vanilla's frame-clock draw census (`rsf_server::determinism::census`) against ours under
//! `+rsf.lockstep`, frame by frame: the first frame whose draws differ and the first key vanilla
//! draws there that ours lacks, then per key vanilla's and ours' draw totals. A key is the site,
//! or for a DoTick jitter draw `DoTick/<invoke method>` (with det-invokes.txt beside the census;
//! the owner's net id is dropped from the totals). Ours' frame = vanilla's + `--offset` (default
//! 1: ours' first step is frame 1).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rsf_server::determinism::census::{self, DO_TICK};

type Frames = BTreeMap<i64, Vec<String>>;

/// A DoTick key without its owner id, for the totals.
fn group(key: &str) -> &str {
    match key.strip_prefix(DO_TICK).and_then(|r| r.rfind('/')) {
        Some(i) => &key[..DO_TICK.len() + i],
        None => key,
    }
}

pub fn diff(vanilla: &Path, ours: &super::Log, offset: i64, frames: i64) -> Result<(String, serde_json::Value, bool), String> {
    let mut v: Frames = BTreeMap::new();
    for d in census::load(vanilla)? {
        v.entry(d.f).or_default().push(d.key);
    }
    let mut o: Frames = BTreeMap::new();
    for r in &ours.recs {
        let f = r.frame.unwrap_or(0) as i64 - offset;
        let key = r.key.clone().unwrap_or_else(|| r.site.clone());
        o.entry(f).or_default().extend(std::iter::repeat_n(key, r.n.unwrap_or(1) as usize));
    }
    let last = v.keys().chain(o.keys()).copied().max().unwrap_or(0).min(frames);
    let mut text = String::new();
    let mut first = serde_json::Value::Null;
    let (mut vt, mut ot): (BTreeMap<&str, u64>, BTreeMap<&str, u64>) = Default::default();
    // per key ours draws: the first frame its draws (full keys, any order: vanilla's invoke list
    // also holds entries ours lacks, whose swap-removes reorder the rest) differ from vanilla's
    let mut parted: BTreeMap<&str, i64> = BTreeMap::new();
    for f in 0..=last {
        let (a, b) = (v.get(&f).map_or(&[][..], Vec::as_slice), o.get(&f).map_or(&[][..], Vec::as_slice));
        a.iter().for_each(|s| *vt.entry(group(s)).or_default() += 1);
        b.iter().for_each(|s| *ot.entry(group(s)).or_default() += 1);
        // a population fill's frame draws ~100,000 of one key: each key once, equal frames not at all
        let groups: BTreeSet<&str> = if a == b { BTreeSet::new() } else { b.iter().map(|s| group(s)).chain(a.iter().map(|s| group(s)).filter(|g| ot.contains_key(g))).collect() };
        for g in groups {
            let only = |xs: &[String]| {
                let mut v = xs.iter().filter(|s| group(s) == g).cloned().collect::<Vec<_>>();
                v.sort_unstable();
                v
            };
            if !parted.contains_key(g) && only(a) != only(b) {
                parted.insert(g, f);
            }
        }
        if first.is_null() && a != b {
            let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            let count = |xs: &[String], s: &String| xs.iter().filter(|x| *x == s).count();
            let missing = a.iter().find(|s| count(a, s) > count(b, s));
            text += &format!("first parting: vanilla frame {f}, draw {i} of {} (ours {}): vanilla {} / ours {}\n", a.len(), b.len(),
                a.get(i).map_or("-", String::as_str), b.get(i).map_or("-", String::as_str));
            text += &format!("first key ours lacks there: {}\n", missing.map_or("-", String::as_str));
            first = serde_json::json!({ "frame": f, "draw": i, "vanilla": a.get(i), "ours": b.get(i), "missing": missing });
        }
    }
    if first.is_null() {
        text += &format!("frames 0..={last}: identical draws\n");
    }
    let mut keys: Vec<(&str, u64, u64)> = vt.keys().chain(ot.keys()).map(|s| (*s, vt.get(s).copied().unwrap_or(0), ot.get(s).copied().unwrap_or(0))).collect();
    keys.sort_unstable();
    keys.dedup();
    keys.sort_by_key(|(_, a, b)| std::cmp::Reverse(a.abs_diff(*b)));
    text += "draws per key (vanilla / ours), largest gap first:\n";
    for (s, a, b) in keys.iter().take(40).filter(|(_, a, b)| a != b) {
        text += &format!("  {a:>8} {b:>8}  {s}\n");
    }
    text += "keys ours draws (vanilla / ours, first frame they part):\n";
    for (s, a, b) in keys.iter().filter(|(s, _, b)| *b > 0 || parted.contains_key(s)) {
        let p = parted.get(s).map_or("-".into(), i64::to_string);
        text += &format!("  {a:>8} {b:>8} {p:>6}  {s}\n");
    }
    let clean = first.is_null();
    let json = serde_json::json!({ "first": first, "parted": parted,
        "keys": keys.iter().map(|(s, a, b)| serde_json::json!([s, a, b])).collect::<Vec<_>>() });
    Ok((text, json, clean))
}
