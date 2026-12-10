//! `stepdiff`: vanilla's steps (stepvanilla) beside ours' (`#[trace_locals]`, `RSF_STEP_OUT`) for
//! one vector, aligned per variable; the first differing value with the 3 steps before it.
//! Pairing and its limits: docs/oracle/STEPDIFF.md § Alignment.

use std::path::{Path, PathBuf};

use crate::mono::Mono;

use rsf_vectors::Vector;
use serde_json::Value;

use crate::steplog::Val;
use crate::stepvanilla::{SiteInfo, show};

/// One side's variable: its assignments in order.
struct Var {
    key: String,
    width: usize,
    vals: Vec<Vec<u8>>,
    /// Step index of each assignment.
    at: Vec<usize>,
}

struct Side {
    vars: Vec<Var>,
    /// Per step: (var, occurrence); `None` for a vanilla reference store.
    of: Vec<Option<(usize, usize)>>,
}

fn side(steps: impl Iterator<Item = (String, Option<Vec<u8>>)>) -> Side {
    let mut s = Side { vars: Vec::new(), of: Vec::new() };
    for (i, (key, bytes)) in steps.enumerate() {
        let Some(b) = bytes else {
            s.of.push(None);
            continue;
        };
        let v = match s.vars.iter().position(|v| v.key == key) {
            Some(v) => v,
            None => {
                s.vars.push(Var { key, width: b.len(), vals: Vec::new(), at: Vec::new() });
                s.vars.len() - 1
            }
        };
        s.of.push(Some((v, s.vars[v].vals.len())));
        s.vars[v].vals.push(b);
        s.vars[v].at.push(i);
    }
    s
}

/// `BasePlayer.<estimatedSpeed>k__BackingField`, `set_estimatedSpeed`, `self.estimated_speed` → `estimatedspeed`.
fn norm(key: &str) -> String {
    let last = key.rsplit(['.', ':']).next().unwrap_or(key);
    let last = last.strip_prefix("set_").unwrap_or(last).replace("k__BackingField", "");
    last.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
}

/// Vanilla var → (ours var, how): same name, else same first value, else next unpaired of the same
/// width. Value and order pairs stay monotone: after the ours var paired to an earlier vanilla var.
fn pair(van: &Side, ours: &Side) -> Vec<Option<(usize, &'static str)>> {
    let mut used = vec![false; ours.vars.len()];
    let mut out: Vec<Option<(usize, &'static str)>> = vec![None; van.vars.len()];
    type Pass<'a> = (&'static str, &'a dyn Fn(&Var, &Var) -> bool);
    let passes: [Pass; 3] = [
        ("name", &|v, o| norm(&v.key) == norm(&o.key)),
        ("value", &|v, o| v.vals[0] == o.vals[0]),
        ("order", &|v, o| v.width == o.width),
    ];
    for (how, ok) in passes {
        for (i, v) in van.vars.iter().enumerate() {
            if out[i].is_some() {
                continue;
            }
            let after = if how == "name" { 0 } else { out[..i].iter().flatten().map(|(j, _)| j + 1).max().unwrap_or(0) };
            if let Some(j) = (after..ours.vars.len()).find(|&j| !used[j] && ok(v, &ours.vars[j])) {
                used[j] = true;
                out[i] = Some((j, how));
            }
        }
    }
    out
}

pub struct Ours {
    pub file: String,
    pub line: u32,
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Ours' steps for `v` from an `RSF_STEP_OUT` file, and its check's outcome.
pub fn load_ours(path: &Path, v: &Vector) -> Result<(Vec<Ours>, String), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e} (ours' vectors test never ran {})", path.display(), v.f))?;
    let row = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|r| r["f"] == v.f.as_str() && r["src"] == v.src.as_str())
        .ok_or_else(|| format!("{}: no steps for {} [{}] (is it ported and wired?)", path.display(), v.f, v.src))?;
    let steps = row["steps"].as_array().cloned().unwrap_or_default();
    let steps = steps
        .iter()
        .map(|s| Ours {
            file: s["file"].as_str().unwrap_or_default().to_owned(),
            line: s["line"].as_u64().unwrap_or_default() as u32,
            name: s["name"].as_str().unwrap_or_default().to_owned(),
            bytes: unhex(s["hex"].as_str().unwrap_or_default()),
        })
        .collect();
    Ok((steps, row["outcome"].as_str().unwrap_or_default().to_owned()))
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}

pub struct Ctx<'a> {
    pub sites: &'a [SiteInfo],
    pub repo: PathBuf,
    /// The overlay's decompiled sources (`<dir>/src`).
    pub src: PathBuf,
}

/// `stepdiff F DIR`: DIR as `tools/stepdiff.sh` leaves it (sites.json, input/F.jsonl, ours.jsonl).
pub fn run(m: &Mono, f: &str, dir: &Path) -> Result<bool, String> {
    let sites = crate::stepvanilla::load_sites(&dir.join("sites.json"))?;
    let input = dir.join("input").join(format!("{f}.jsonl"));
    let v = rsf_vectors::format::load(&input)?.into_iter().next().ok_or_else(|| format!("{}: empty", input.display()))?;
    let (ours, outcome) = load_ours(&dir.join("ours.jsonl"), &v)?;
    println!("== stepdiff {f} [{}]", v.src);
    let (logged, threw) = crate::stepvanilla::steps(m, &v);
    let van: Vec<(u32, Val)> = logged.into_iter().map(|s| (s.site, s.val)).collect();
    match &threw {
        Err(e) if e.starts_with(crate::vport::PRE_INCOMPLETE) => {
            println!("SKIPPED: {e}");
            return Ok(false);
        }
        Err(e) if van.is_empty() => return Err(e.clone()),
        Err(e) => println!("note: vanilla threw after {} steps; compared up to there: {e}", van.len()),
        Ok(()) => {}
    }
    let panicked = outcome.contains("panicked").then_some(outcome.as_str());
    // a vector ours skipped (an unsettable `pre`) logs no step: without this it reads as a pass
    if outcome.starts_with("Skip") || (ours.is_empty() && !van.is_empty() && panicked.is_none()) {
        println!("SKIPPED: ours compared nothing ({} vanilla steps, 0 ours): {outcome}", van.len());
        return Ok(false);
    }
    if outcome.starts_with("FailUnmodelled") {
        println!("note: ours ran on a partly unmodelled pre, so its world isn't vanilla's: {outcome}");
    }
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let clean = report(&Ctx { sites: &sites, repo, src: dir.join("src") }, &van, &ours, panicked)?;
    // a clean compare of a truncated vanilla run is partial, never a pass
    if clean && threw.is_err() {
        println!("PARTIAL: equal up to vanilla's throw, nothing after it compared");
    }
    Ok(clean && threw.is_ok())
}

/// Prints the report; `Ok(true)` when every paired value matched. `panicked`: ours' check outcome when it panicked.
pub fn report(cx: &Ctx, van: &[(u32, Val)], ours: &[Ours], panicked: Option<&str>) -> Result<bool, String> {
    let site = |id: u32| crate::stepvanilla::site(cx.sites, id).ok_or_else(|| format!("site {id} not in sites.json"));
    let mut vkeys = Vec::new();
    for (id, val) in van {
        let s = site(*id)?;
        vkeys.push((format!("{}|{}", s.method, s.target), match val {
            Val::Bits(b) => Some(b.clone()),
            Val::Ref(_) => None,
        }));
    }
    let vs = side(vkeys.into_iter());
    let os = side(ours.iter().map(|o| (format!("{}:{}", o.file, o.name), Some(o.bytes.clone()))));
    let pairs = pair(&vs, &os);
    let line_of = |k: usize| -> Result<String, String> {
        let (id, val) = &van[k];
        let s = site(*id)?;
        Ok(format!("C#   {}:{:<4} {:<32} = {}  | {}", cx.src.join(&s.src).display(), s.line, s.target, show(&s.ty, val), s.text.trim()))
    };
    let ours_line = |j: usize, ty: &str| {
        let o = &ours[j];
        let text = std::fs::read_to_string(cx.repo.join(&o.file)).ok().and_then(|t| t.lines().nth(o.line as usize - 1).map(|l| l.trim().to_owned()));
        format!("ours {}:{:<4} {:<32} = {}  | {}", o.file, o.line, o.name, show(ty, &Val::Bits(o.bytes.clone())), text.unwrap_or_default())
    };
    let mut prior: Vec<String> = Vec::new();
    let mut reached = 0;
    let mut compared = 0;
    for (k, of) in vs.of.iter().enumerate() {
        let Some((var, occ)) = *of else { continue };
        let ty = site(van[k].0)?.ty.clone();
        let got = pairs[var].and_then(|(o, _)| os.vars[o].at.get(occ).copied());
        // ours' log ran out on a panic: the first vanilla store past it is where ours died
        if got.is_none() && panicked.is_some() && reached >= ours.len() {
            println!("ours panicked at vanilla step {} of {} ({}): {}", k + 1, van.len(), short(&vs.vars[var].key), panicked.unwrap_or_default());
            println!("  {}", line_of(k)?);
            println!("before it:");
            for p in prior.iter().rev().take(3).rev() {
                println!("{p}");
            }
            return Ok(false);
        }
        // fewer assignments on ours (a store folded into a struct literal, a branch) is shape, not value
        let (Some((o, how)), Some(j)) = (pairs[var], got) else { continue };
        reached = reached.max(j + 1);
        compared += 1;
        if ours[j].bytes == vs.vars[var].vals[occ] {
            prior.push(format!("  = {}\n    {}", line_of(k)?, ours_line(j, &ty)));
            continue;
        }
        println!("first difference at vanilla step {} of {} ({} ↔ {}, paired by {how}):", k + 1, van.len(), short(&vs.vars[var].key), short(&os.vars[o].key));
        println!("  {}\n  {}", line_of(k)?, ours_line(j, &ty));
        println!("before it:");
        for p in prior.iter().rev().take(3).rev() {
            println!("{p}");
        }
        let v = vanilla_unpaired(&vs, &pairs);
        if !v.is_empty() {
            println!("vanilla only (not compared): {}", v.join(", "));
        }
        shape_notes(&vs, &os, &pairs);
        return Ok(false);
    }
    if compared == 0 {
        println!("SKIPPED: no value compared ({} vanilla steps, {} ours, none paired)", van.len(), ours.len());
        shape_notes(&vs, &os, &pairs);
        return Ok(false);
    }
    let v = vanilla_unpaired(&vs, &pairs);
    let tail = match v.len() {
        0 => "every vanilla store paired".to_owned(),
        1 => format!("1 vanilla store unpaired: {}", v[0]),
        n => format!("{n} vanilla stores unpaired: {}", v.join(", ")),
    };
    println!("no difference: {} vanilla steps, {} ours, every paired value equal; {tail}", van.len(), ours.len());
    shape_notes(&vs, &os, &pairs);
    Ok(true)
}

/// Vanilla variables with no ours pair: never compared, so a clean result says nothing about them.
fn vanilla_unpaired<'a>(vs: &'a Side, pairs: &[Option<(usize, &str)>]) -> Vec<&'a str> {
    vs.vars.iter().zip(pairs).filter(|(_, p)| p.is_none()).map(|(v, _)| short(&v.key)).collect()
}

/// Assignment-count mismatches and ours-only variables.
fn shape_notes(vs: &Side, os: &Side, pairs: &[Option<(usize, &str)>]) {
    for (v, p) in vs.vars.iter().zip(pairs) {
        if let Some((o, _)) = p
            && os.vars[*o].vals.len() != v.vals.len()
        {
            println!("assigned {}× on vanilla, {}× on ours (compared up to the fewer): {}", v.vals.len(), os.vars[*o].vals.len(), short(&v.key));
        }
    }
    let mut used = vec![false; os.vars.len()];
    pairs.iter().flatten().for_each(|(j, _)| used[*j] = true);
    let o: Vec<_> = os.vars.iter().zip(&used).filter(|(_, u)| !**u).map(|(v, _)| short(&v.key)).collect();
    if !o.is_empty() {
        println!("ours only (not compared): {}", o.join(", "));
    }
}

/// A var key without its method (vanilla `method|target`) or path (ours `file:name`).
fn short(key: &str) -> &str {
    key.rsplit(['|', ':']).next().unwrap_or(key)
}
