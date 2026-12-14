//! `vfuzz`: rsf-io ports against vanilla on mutated `pre` states. Each seed vector (one the oracle
//! and the port both pass) is mutated (scalar fields of every node, scalar args), vanilla runs on
//! it, and its observed result becomes the synthetic vector's `post`/`ret`, checked against the
//! port by rsf-vectors' own comparison. Callees are not compared (the oracle doesn't see them).

use std::collections::{BTreeMap, HashSet};

use rsf_vectors::check::{Observed, Outcome, check};
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use crate::inputs::{Rng, f32_any};
use crate::mono::Mono;
use crate::vcmd::{IoPorts, io_dirs, load_dir};
use crate::vport::{MonoPort, Replay};

/// Member names whose values are identities or wiring, kept as recorded.
pub fn wiring(path: &str) -> bool {
    path.contains("uid") || path.contains("connectedTo") || path.contains("Slot") || path.contains("IsDestroyed") || path.contains("ioType") || path.ends_with(".type") || path.contains("PowergridStage")
}

fn mutate_scalar(v: &Value, r: &mut Rng) -> Value {
    match v {
        Value::Bool(b) => Value::Bool(!b),
        Value::Number(n) if n.is_i64() || n.is_u64() => {
            let x = n.as_i64().unwrap_or(0);
            let pick = match r.below(8) {
                0 => 0,
                1 => 1,
                2 => -1,
                3 => x + 1,
                4 => x - 1,
                5 => r.below(200) as i64,
                6 => r.below(16) as i64,
                _ => i64::from(i32::MAX) - r.below(3) as i64,
            };
            if n.is_u64() && pick < 0 { Value::from(0) } else { Value::from(pick) }
        }
        Value::String(s) if s.starts_with("0x") && s.len() == 10 => {
            let bits = match r.below(3) {
                0 => f32_any(r),
                1 => (r.sym(200.0)).to_bits(),
                _ => (r.below(64) as f32 * 0.25).to_bits(),
            };
            Value::from(format!("0x{bits:08x}"))
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| if r.below(2) == 0 { mutate_scalar(x, r) } else { x.clone() }).collect()),
        other => other.clone(),
    }
}

/// No IL caller can pass a scalar sNaN (`ldarg` quiets it: rsf_cast::f32_load), so float args don't carry one.
pub fn quiet_float_args(args: &mut Map<String, Value>) {
    for v in args.values_mut() {
        if let Value::String(s) = v
            && let Some(bits) = s.strip_prefix("0x").filter(|h| h.len() == 8).and_then(|h| u32::from_str_radix(h, 16).ok())
        {
            *v = Value::from(format!("0x{:08x}", rsf_unity::cast::f32_load(f32::from_bits(bits)).to_bits()));
        }
    }
}

/// `frozen`: `Type.path`s the oracle can't build; they keep the seed's values (which both sides passed with).
fn mutate_map(ty: &str, m: &mut Map<String, Value>, r: &mut Rng, rate: u64, frozen: &HashSet<String>) {
    for (k, v) in m.iter_mut() {
        if !wiring(k) && !frozen.contains(&format!("{ty}.{k}")) && r.below(100) < rate {
            *v = mutate_scalar(v, r);
        }
    }
}

fn changed(before: Option<&Map<String, Value>>, after: Option<&Map<String, Value>>) -> Map<String, Value> {
    let (Some(b), Some(a)) = (before, after) else { return Map::new() };
    a.iter().filter(|(k, val)| b.get(*k) != Some(*val)).map(|(k, val)| (k.clone(), val.clone())).collect()
}

/// The vector vanilla's run on `pre` describes: fields it changed (read back before vs after, so
/// encoding asymmetries cancel) as `post`, its return as `ret`. Invokes and statics the oracle
/// can't read are dropped from `pre`, so the port isn't held to them.
pub fn synth(v: &Vector, before: &Observed, after: &Observed) -> Vector {
    let mut s = v.clone();
    s.partial = true;
    s.oracle = true;
    // the seed's Save msg, which the oracle doesn't observe
    s.msg = None;
    s.ret = v.ret.as_ref().and(after.ret.clone());
    s.post.nodes.clear();
    for n in &mut s.pre.nodes {
        n.inv = None;
        let (b, a) = match n.id {
            Some(id) => (before.nodes.get(&id), after.nodes.get(&id)),
            None => (before.this_node.as_ref(), after.this_node.as_ref()),
        };
        let ch = changed(b, a);
        if !ch.is_empty() {
            s.post.nodes.push(Node { v: ch, inv: None, save: None, ..n.clone() });
        }
    }
    s.pre.s.retain(|k, _| before.statics.contains_key(k));
    s.post.s = changed(Some(&before.statics), Some(&after.statics));
    s.post.rng = after.rng;
    s
}

#[derive(Default)]
struct Tally {
    seeds: usize,
    agree: usize,
    diff: usize,
    vanilla_threw: usize,
    port_skip: usize,
    first: Option<String>,
    threw: Option<String>,
    skip_why: BTreeMap<String, usize>,
}

/// `vfuzz N [fn-or-type…]`: N mutations per seed vector. Default fns: the logic gates and batteries.
pub fn run(m: &Mono, root: &std::path::Path, n: u64, only: Vec<String>) -> Result<bool, String> {
    let only = if only.is_empty() {
        ["ANDSwitch", "ORSwitch", "XORSwitch", "NANDSwitch", "NORSwitch", "XNORSwitch", "RANDSwitch", "ElectricBattery"].map(String::from).to_vec()
    } else {
        only
    };
    let ours = IoPorts::new();
    let oracle = MonoPort { m, only };
    let mut tally: BTreeMap<String, Tally> = BTreeMap::new();
    let mut r = Rng::new(0x5eed);
    for dir in io_dirs(root) {
        for v in load_dir(&dir)?.into_iter().filter(|v| oracle.wants(&v.f)) {
            let probed: HashSet<String> = std::iter::once(v.f.clone()).chain(v.calls.iter().map(|c| c.f.clone())).collect();
            // seeds: vectors both sides pass as recorded
            if check(&oracle, &v, &probed) != Outcome::Pass || check(&ours, &v, &probed) != Outcome::Pass {
                continue;
            }
            let frozen: HashSet<String> = match oracle.observe(&v) {
                Ok(o) => o.unmodelled.iter().filter_map(|u| u.split_once(": ").map(|(p, _)| p.to_string())).collect(),
                Err(_) => continue,
            };
            let t = tally.entry(v.f.clone()).or_default();
            t.seeds += 1;
            eprintln!("seed {} {}", v.f, v.src);
            for _ in 0..n {
                let mut mv = v.clone();
                for node in &mut mv.pre.nodes {
                    mutate_map(&node.ty, &mut node.v, &mut r, 30, &frozen);
                }
                mutate_map("arg", &mut mv.args, &mut r, 50, &frozen);
                quiet_float_args(&mut mv.args);
                let Replay { before, after, .. } = match oracle.replay(&mv) {
                    Ok(o) => o,
                    Err(e) => {
                        t.vanilla_threw += 1;
                        t.threw.get_or_insert(e);
                        continue;
                    }
                };
                match check(&ours, &synth(&mv, &before, &after), &probed) {
                    Outcome::Pass => t.agree += 1,
                    Outcome::Skip(why) => {
                        t.port_skip += 1;
                        *t.skip_why.entry(why.chars().take(80).collect()).or_default() += 1;
                    }
                    Outcome::Fail(e) | Outcome::FailUnmodelled(e) => {
                        t.diff += 1;
                        t.first.get_or_insert_with(|| format!("{e} [seed {}; args {}]", v.src, Value::Object(mv.args.clone())));
                    }
                }
            }
        }
    }
    let mut ok = true;
    for (f, t) in &tally {
        ok &= t.diff == 0;
        println!(
            "{} {f}: seeds {} agree {} diff {} vanilla-threw {} port-skip {}",
            if t.diff == 0 { "ok  " } else { "DIFF" },
            t.seeds,
            t.agree,
            t.diff,
            t.vanilla_threw,
            t.port_skip
        );
        if let Some(e) = &t.first {
            println!("     first: {e}");
        }
        if let Some((why, n)) = t.skip_why.iter().max_by_key(|(_, n)| **n) {
            println!("     port-skip ×{n}: {why}");
        }
        if let Some(e) = &t.threw {
            println!("     threw: {}", e.chars().take(200).collect::<String>());
        }
    }
    Ok(ok)
}
