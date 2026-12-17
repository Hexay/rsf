//! `synth OUT [--mut N] [--max-seeds N] [--only F,…] SEED_DIR…`: the oracle batch's vanilla side
//! (docs/oracle/BATCH.md). Per fn, each seed vector the oracle replays faithfully (its self-check
//! passes), its one-field alterations (singles.rs) and `--mut` mutations within the observed ranges
//! (ranges.rs) run through vanilla; what it changed becomes a synthetic vector (vfuzz::synth, keep.rs) in
//! `OUT/vectors/<fn>.jsonl`, and a summary in `OUT/vanilla/<fn>.json`. A fn whose key (its seeds, the ranges
//! they touch, the options, `RSF_ORACLE_BIN`) is unchanged is skipped; one whose `.started` marker outlives a
//! crash is recorded as `crashed` and skipped on the rerun (tools/oracle/batch.py restarts this command).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use rsf_vectors::Vector;
use rsf_vectors::check::{Outcome, check, load_dir};
use rsf_vectors::tier::Corpus;
use serde_json::{Value, json};

use crate::inputs::Rng;
use crate::keep::{Keep, Sum};
use crate::mono::Mono;
use crate::ranges::Ranges;
use crate::vport::{MonoPort, Replay};

struct Opts {
    out: PathBuf,
    muts: u64,
    max_seeds: usize,
    only: Vec<String>,
    roots: Vec<PathBuf>,
}

fn parse(args: Vec<String>) -> Result<Opts, String> {
    let mut it = args.into_iter();
    let out = it.next().ok_or("synth OUT [--mut N] [--max-seeds N] [--only F,…] SEED_DIR…")?.into();
    let mut o = Opts { out, muts: 16, max_seeds: 24, only: Vec::new(), roots: Vec::new() };
    while let Some(a) = it.next() {
        let mut val = || it.next().ok_or(format!("{a} wants a value"));
        match a.as_str() {
            "--mut" => o.muts = val()?.parse().map_err(|e| format!("--mut: {e}"))?,
            "--max-seeds" => o.max_seeds = val()?.parse().map_err(|e| format!("--max-seeds: {e}"))?,
            "--only" => o.only = val()?.split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect(),
            _ => o.roots.push(a.into()),
        }
    }
    if o.roots.is_empty() {
        return Err("synth: no seed dir".into());
    }
    Ok(o)
}

/// `vectors:server:core-player` for root `data/vectors`, dir `data/vectors/server/core-player`.
fn tag(root: &Path, dir: &Path) -> String {
    let base = root.file_name().map_or("seed".into(), |n| n.to_string_lossy().into_owned());
    let rel = dir.strip_prefix(root).unwrap_or(Path::new(""));
    std::iter::once(base).chain(rel.iter().map(|c| c.to_string_lossy().into_owned())).collect::<Vec<_>>().join(":")
}

/// Seeds by fn, each with its `src` made unique across roots (`<tag>:<src>`), at most `max` per fn, and every
/// recording as the corpus tiers are judged against. A fn with only
/// [`evidence::untrusted`](rsf_vectors::evidence::untrusted) seeds stays, empty, so its old outputs are replaced.
fn seeds(o: &Opts) -> Result<(BTreeMap<String, Vec<Vector>>, Corpus), String> {
    let mut by: BTreeMap<String, Vec<Vector>> = BTreeMap::new();
    let mut corpus = Corpus::default();
    for root in &o.roots {
        for mut v in load_dir(root)? {
            let of = by.entry(v.f.clone()).or_default();
            if rsf_vectors::evidence::untrusted(&v) {
                continue;
            }
            if !crate::itemgen::generated(&v) {
                corpus.add(&v);
            }
            v.src = format!("{}:{}", tag(root, &v.dir), v.src);
            if of.len() < o.max_seeds {
                of.push(v);
            }
        }
    }
    Ok((by, corpus))
}

fn key(o: &Opts, seeds: &[Vector], ranges: &Ranges) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (o.muts, std::env::var("RSF_ORACLE_BIN").unwrap_or_default()).hash(&mut h);
    for v in seeds {
        serde_json::to_string(v).unwrap_or_default().hash(&mut h);
    }
    ranges.fingerprint(seeds).hash(&mut h);
    format!("{:016x}", h.finish())
}

fn write_atomic(p: &Path, text: &str) -> Result<(), String> {
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, p)).map_err(|e| format!("{}: {e}", p.display()))
}

/// Why vanilla's replay of `seed` can't be trusted: it doesn't give the recorded result.
fn untrusted(oracle: &MonoPort, seed: &Vector) -> Option<String> {
    if crate::itemgen::generated(seed) {
        return None;
    }
    // the oracle builds and reads fields only (STEPDIFF.md § Input): its self-check can't pair a save or msg
    let mut fields_only = seed.clone();
    fields_only.pre.nodes.iter_mut().chain(fields_only.post.nodes.iter_mut()).for_each(|n| n.save = None);
    fields_only.msg = None;
    // both sides run without a lost value, and its tier says the state wasn't recorded
    fields_only.lost.clear();
    let probed: HashSet<String> = std::iter::once(seed.f.clone()).chain(seed.calls.iter().map(|c| c.f.clone())).collect();
    match check(oracle, &fields_only, &probed) {
        Outcome::Pass => None,
        Outcome::Skip(why) => Some(format!("seed: {why}")),
        Outcome::Fail(why) | Outcome::FailUnmodelled(why) => Some(format!("self-check: {}", why.split(": vanilla").next().unwrap_or(&why))),
    }
}

/// One fn: its synthetic vectors (jsonl) and summary. `rng`s: the mutations', the one-field alterations'.
fn one(oracle: &MonoPort, corpus: &Corpus, seeds: &[Vector], ranges: &Ranges, muts: u64, [r, rs]: [&mut Rng; 2]) -> Result<(String, Sum), String> {
    let mut keep = Keep::new(oracle, corpus);
    let mut trusted = Vec::new();
    // a seed with an Item recorded without `info` runs once per candidate definition (itemdefs.rs `variants`)
    let expanded: Vec<(usize, Vector)> =
        seeds.iter().enumerate().flat_map(|(i, sd)| crate::itemdefs::variants(sd, ITEM_CANDIDATES).into_iter().map(move |w| (i, w))).collect();
    let mut per_seed = vec![0usize; seeds.len()];
    for (i, seed) in &expanded {
        if per_seed[*i] >= ITEM_TRUSTED {
            continue;
        }
        if let Some(why) = untrusted(oracle, seed) {
            keep.s.untrusted += 1;
            keep.s.why(&why);
            continue;
        }
        let Ok(Replay { after, gaps, .. }) = oracle.replay(seed) else { continue };
        let frozen: BTreeSet<String> = after.unmodelled.iter().filter_map(|u| u.split_once(": ").map(|(p, _)| p.to_owned())).collect();
        keep.s.stale = gaps.into_iter().map(|g| g.field).collect();
        keep.s.unmodelled.extend(frozen.iter().take(8).cloned());
        keep.s.lost.extend(rsf_vectors::tier::lost(seed));
        keep.s.trusted += 1;
        per_seed[*i] += 1;
        let text = |v: &Vector| serde_json::to_string(&v.pre).unwrap_or_default();
        let recorded = !crate::itemgen::generated(seed) && text(seed) == text(&seeds[*i]);
        keep.input(seed.clone(), format!("{}~0", seed.src), recorded)?;
        for (k, mv) in crate::singles::singles(seed, ranges, &frozen, SINGLES_CAP / seeds.len(), rs).into_iter().enumerate() {
            keep.input(unanswered(mv), format!("{}~s{k}", seed.src), false)?;
        }
        for k in 1..=muts {
            keep.input(unanswered(ranges.mutate(seed, 30, &frozen, r)), format!("{}~{k}", seed.src), false)?;
        }
        trusted.push((seed, frozen, keep.s.stale.clone()));
    }
    if keep.s.inputs == keep.s.defaults {
        let before = keep.s.inputs;
        let per_seed = WIDEN_CAP / trusted.len().max(1);
        for (seed, frozen, stale) in &trusted {
            keep.s.stale.clone_from(stale);
            for (k, mv) in crate::widen::variants(seed, frozen, per_seed).enumerate() {
                keep.input(unanswered(mv), format!("{}~w{k}", seed.src), false)?;
            }
        }
        keep.s.widened = keep.s.inputs - before;
    }
    Ok((keep.out, keep.s))
}

/// A changed state with the seed's callee answers dropped: they answered the seed's state (Bike HasDriver).
fn unanswered(mut v: Vector) -> Vector {
    for c in &mut v.calls {
        c.ret = None;
        c.rng = None;
    }
    v
}

/// Candidate definitions tried per Item recorded without `info`, and how many that replay the recorded post
/// are kept per seed (itemdefs.rs `variants`).
const ITEM_CANDIDATES: usize = 24;
const ITEM_TRUSTED: usize = 2;

/// One-field alterations per fn, split over its seeds.
const SINGLES_CAP: usize = 240;

/// Widen pass inputs per fn (widen.rs), split over its trusted seeds.
const WIDEN_CAP: usize = 512;

pub fn run(m: &Mono, args: Vec<String>) -> Result<bool, String> {
    let o = parse(args)?;
    let (vdir, sdir, gdir) = (o.out.join("vectors"), o.out.join("vanilla"), o.out.join("gaps"));
    for d in [&vdir, &sdir, &gdir] {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let (by, corpus) = seeds(&o)?;
    let all: Vec<Vector> = by.values().flatten().cloned().collect();
    let ranges = Ranges::of(&all);
    let oracle = MonoPort { m, only: o.only.clone() };
    let fns: Vec<&String> = by.keys().filter(|f| oracle.wants(f)).collect();
    write_atomic(&o.out.join("fns.txt"), &fns.iter().map(|f| format!("{f}\n")).collect::<String>())?;
    let (mut ran, mut fresh) = (0, 0);
    for (f, seeds) in &by {
        if !oracle.wants(f) {
            continue;
        }
        let k = key(&o, seeds, &ranges);
        let (sum, started) = (sdir.join(format!("{f}.json")), sdir.join(format!("{f}.started")));
        let old: Option<Value> = std::fs::read_to_string(&sum).ok().and_then(|t| serde_json::from_str(&t).ok());
        if old.as_ref().is_some_and(|j| j["key"] == k.as_str()) {
            fresh += 1;
            continue;
        }
        if std::fs::read_to_string(&started).is_ok_and(|t| t.trim() == k) {
            eprintln!("synth: {f} crashed the last run; recorded, skipped");
            write_atomic(&sum, &json!({ "key": k, "crashed": true, "seeds": seeds.len() }).to_string())?;
            _ = std::fs::remove_file(vdir.join(format!("{f}.jsonl")));
            _ = std::fs::remove_file(&started);
            continue;
        }
        write_atomic(&started, &k)?;
        let t = std::time::Instant::now();
        let seed = u64::from_str_radix(&k, 16).unwrap_or(1);
        let (text, s) = one(&oracle, &corpus, seeds, &ranges, o.muts, [&mut Rng::new(seed), &mut Rng::new(seed ^ 1)])?;
        write_atomic(&vdir.join(format!("{f}.jsonl")), &text)?;
        write_atomic(&gdir.join(format!("{f}.tsv")), &s.gap_log)?;
        write_atomic(&sum, &s.json(&k, seeds.len(), t.elapsed().as_secs_f64()).to_string())?;
        _ = std::fs::remove_file(&started);
        ran += 1;
        eprintln!("synth: {f}: {} of {} seeds trusted, {} inputs ({:.1} s)", s.trusted, seeds.len(), s.inputs, t.elapsed().as_secs_f64());
    }
    println!("synth: {ran} fns run, {fresh} up to date");
    Ok(true)
}
