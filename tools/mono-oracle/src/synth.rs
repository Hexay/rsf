//! `synth OUT [--mut N] [--max-seeds N] [--only F,…] SEED_DIR…`: the oracle batch's vanilla side
//! (docs/oracle/BATCH.md). Per fn, each seed vector the oracle replays faithfully (its self-check
//! passes) plus `--mut` mutations within the observed ranges (ranges.rs) runs through vanilla; what
//! it changed becomes a synthetic vector (vfuzz::synth) in `OUT/vectors/<fn>.jsonl`, and a summary in
//! `OUT/vanilla/<fn>.json`. A fn whose key (its seeds, the ranges they touch, the options,
//! `RSF_ORACLE_BIN`) is unchanged is skipped; one whose `.started` marker outlives a crash is recorded as
//! `crashed` and skipped on the rerun (tools/oracle/batch.py restarts this command).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use rsf_vectors::check::{Outcome, check, load_dir};
use rsf_vectors::Vector;
use serde_json::{Value, json};

use crate::inputs::Rng;
use crate::mono::Mono;
use crate::ranges::Ranges;
use crate::vfuzz::{quiet_float_args, synth};
use crate::vport::MonoPort;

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

/// Seeds by fn, each with its `src` made unique across roots (`<tag>:<src>`), at most `max` per fn. A fn with only
/// [`evidence::untrusted`](rsf_vectors::evidence::untrusted) ones stays, empty, so its old outputs are replaced.
fn seeds(o: &Opts) -> Result<BTreeMap<String, Vec<Vector>>, String> {
    let mut by: BTreeMap<String, Vec<Vector>> = BTreeMap::new();
    for root in &o.roots {
        for mut v in load_dir(root)? {
            let of = by.entry(v.f.clone()).or_default();
            if rsf_vectors::evidence::untrusted(&v) {
                continue;
            }
            v.src = format!("{}:{}", tag(root, &v.dir), v.src);
            of.push(v);
        }
    }
    by.values_mut().for_each(|v| v.truncate(o.max_seeds));
    Ok(by)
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

/// Nothing vanilla changed and a default (or no) return: no port check can prove anything on it.
fn noop(s: &Vector) -> bool {
    s.post.nodes.is_empty() && s.post.s.is_empty() && s.post.rng == s.pre.rng && s.ret.as_ref().is_none_or(rsf_vectors::paired::default)
}

#[derive(Default)]
struct Sum {
    trusted: usize,
    inputs: usize,
    noop: usize,
    threw: usize,
    untrusted: usize,
    dup: usize,
    /// Of `inputs`, the no-ops kept for their default return (`KEEP_DEFAULTS`).
    defaults: usize,
    /// Inputs from the widen pass (widen.rs), when the in-range ones were all no-ops.
    widened: usize,
    reasons: BTreeMap<String, usize>,
    unmodelled: BTreeSet<String>,
    /// Inputs dropped because vanilla's built state wasn't the listed one (faithful.rs), by first field.
    differs: BTreeMap<String, usize>,
    gap_log: String,
    /// Fields the current seed itself doesn't reproduce.
    stale: BTreeSet<String>,
}

impl Sum {
    fn why(&mut self, r: &str) {
        *self.reasons.entry(r.chars().take(100).collect()).or_default() += 1;
    }
}

/// One fn: its synthetic vectors (jsonl) and summary.
fn one(oracle: &MonoPort, seeds: &[Vector], ranges: &Ranges, muts: u64, r: &mut Rng) -> (String, Sum) {
    let mut s = Sum::default();
    let mut out = String::new();
    let mut seen = HashSet::new();
    let mut trusted = Vec::new();
    // a seed with an Item recorded without `info` runs once per candidate definition (itemdefs.rs `variants`)
    let expanded: Vec<(usize, Vector)> =
        seeds.iter().enumerate().flat_map(|(i, sd)| crate::itemdefs::variants(sd, ITEM_CANDIDATES).into_iter().map(move |w| (i, w))).collect();
    let mut per_seed = vec![0usize; seeds.len()];
    for (i, seed) in &expanded {
        if per_seed[*i] >= ITEM_TRUSTED {
            continue;
        }
        // the oracle builds and reads fields only (STEPDIFF.md § Input): its self-check can't pair a save or msg
        let mut fields_only = seed.clone();
        fields_only.pre.nodes.iter_mut().chain(fields_only.post.nodes.iter_mut()).for_each(|n| n.save = None);
        fields_only.msg = None;
        let probed: HashSet<String> = std::iter::once(seed.f.clone()).chain(seed.calls.iter().map(|c| c.f.clone())).collect();
        let verdict = if crate::itemgen::generated(seed) { Outcome::Pass } else { check(oracle, &fields_only, &probed) };
        match verdict {
            Outcome::Pass => {}
            Outcome::Skip(why) => {
                s.untrusted += 1;
                s.why(&format!("seed: {why}"));
                continue;
            }
            Outcome::Fail(why) | Outcome::FailUnmodelled(why) => {
                s.untrusted += 1;
                s.why(&format!("self-check: {}", why.split(": vanilla").next().unwrap_or(&why)));
                continue;
            }
        }
        let Ok((_, o, gaps)) = oracle.replay(seed) else { continue };
        let frozen: BTreeSet<String> = o.unmodelled.iter().filter_map(|u| u.split_once(": ").map(|(p, _)| p.to_owned())).collect();
        s.stale = gaps.into_iter().map(|g| g.field).collect();
        s.unmodelled.extend(frozen.iter().take(8).cloned());
        s.trusted += 1;
        per_seed[*i] += 1;
        for k in 0..=muts {
            let mv = if k == 0 { seed.clone() } else { ranges.mutate(seed, 30, &frozen, r) };
            input(oracle, mv, format!("{}~{k}", seed.src), &mut s, &mut seen, &mut out);
        }
        trusted.push((seed, frozen, s.stale.clone()));
    }
    if s.inputs == s.defaults {
        let before = s.inputs;
        let per_seed = WIDEN_CAP / trusted.len().max(1);
        for (seed, frozen, stale) in &trusted {
            s.stale.clone_from(stale);
            for (k, mv) in crate::widen::variants(seed, frozen, per_seed).enumerate() {
                input(oracle, mv, format!("{}~w{k}", seed.src), &mut s, &mut seen, &mut out);
            }
        }
        s.widened = s.inputs - before;
    }
    (out, s)
}

/// Candidate definitions tried per Item recorded without `info`, and how many that replay the recorded post
/// are kept per seed (itemdefs.rs `variants`).
const ITEM_CANDIDATES: usize = 24;
const ITEM_TRUSTED: usize = 2;

/// Widen pass inputs per fn (widen.rs), split over its trusted seeds.
const WIDEN_CAP: usize = 512;

/// No-op inputs kept per fn for their default return (`false`, 0): a port that always returns the other value
/// must fail one (docs/oracle/BATCH.md § Proven).
const KEEP_DEFAULTS: usize = 16;

/// Vanilla on `mv`: its synthetic vector appended to `out` unless a duplicate, a throw or a no-op.
fn input(oracle: &MonoPort, mut mv: Vector, src: String, s: &mut Sum, seen: &mut HashSet<String>, out: &mut String) {
    quiet_float_args(&mut mv.args);
    mv.src = src;
    if !seen.insert(serde_json::to_string(&(&mv.pre, &mv.args)).unwrap_or_default()) {
        s.dup += 1;
        return;
    }
    match oracle.replay(&mv) {
        Err(e) => {
            s.threw += 1;
            s.why(&e);
        }
        Ok((before, after, gaps)) => {
            if let Some(field) = crate::faithful::settle(&mut mv, gaps, &s.stale, &mut s.gap_log) {
                *s.differs.entry(field).or_default() += 1;
                return;
            }
            let v = synth(&mv, &before, &after);
            if noop(&v) {
                s.noop += 1;
                // Gotcha: value.rs encodes an object it can't represent as null, so a null return isn't evidence
                if s.defaults >= KEEP_DEFAULTS || v.ret.as_ref().is_none_or(Value::is_null) {
                    return;
                }
                s.defaults += 1;
            }
            s.inputs += 1;
            out.push_str(&serde_json::to_string(&v).unwrap_or_default());
            out.push('\n');
        }
    }
}

pub fn run(m: &Mono, args: Vec<String>) -> Result<bool, String> {
    let o = parse(args)?;
    let (vdir, sdir, gdir) = (o.out.join("vectors"), o.out.join("vanilla"), o.out.join("gaps"));
    for d in [&vdir, &sdir, &gdir] {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let by = seeds(&o)?;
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
        let mut r = Rng::new(u64::from_str_radix(&k, 16).unwrap_or(1));
        let (text, s) = one(&oracle, seeds, &ranges, o.muts, &mut r);
        write_atomic(&vdir.join(format!("{f}.jsonl")), &text)?;
        write_atomic(&gdir.join(format!("{f}.tsv")), &s.gap_log)?;
        let j = json!({
            "differs": s.differs,
            "key": k, "seeds": seeds.len(), "trusted": s.trusted, "untrusted": s.untrusted, "inputs": s.inputs,
            "noop": s.noop, "defaults": s.defaults, "threw": s.threw, "dup": s.dup, "widened": s.widened, "reasons": s.reasons, "unmodelled": s.unmodelled,
            "secs": t.elapsed().as_secs_f64(),
        });
        write_atomic(&sum, &j.to_string())?;
        _ = std::fs::remove_file(&started);
        ran += 1;
        eprintln!("synth: {f}: {} of {} seeds trusted, {} inputs ({:.1} s)", s.trusted, seeds.len(), s.inputs, t.elapsed().as_secs_f64());
    }
    println!("synth: {ran} fns run, {fresh} up to date");
    Ok(true)
}
