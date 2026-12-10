//! T8, emit-vs-hand differential fuzz (research/review-2026-12-09-speed-exactness.md § 4): each vector
//! of an emitted fn is mutated (its args' and `pre` nodes' floats, bools and small ints) and every
//! mutant runs through the hand port and the emitted body; their `Observed` states must agree. No
//! vanilla is involved, so a `DIFF` is an omission in one of the two (or a binding gap: one-sided
//! `unbound` is a skip, a `via registry` run reads through the harness's own paths).
//! `RSF_FUZZ_N` mutants per vector (default 4), `RSF_EMIT_DIRS` narrows the suites.
//! `cargo test --profile sim -p rsf-server --features emit --test emit_fuzz -- --nocapture`.
#![cfg(feature = "emit")]
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use rsf_server::vector::ServerPort;
use rsf_vectors::check::{Observed, Port, load_dir};
use rsf_vectors::format::Vector;
use serde_json::Value;

/// xorshift64*: mutants are a pure function of the vector's src and the mutant index.
struct Rng(u64);

impl Rng {
    fn of(src: &str, i: u64) -> Self {
        let h = src.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        Self((h ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15)) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn pick(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Keys naming references or identities: mutating them only breaks the state build.
fn frozen(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    ["id", "uid", "owner", "prefab", "parent", "entity", "net", "skin", "item"].iter().any(|w| k.contains(w))
}

fn mutate_f32(r: &mut Rng, bits: u32) -> u32 {
    let f = f32::from_bits(bits);
    let g = match r.pick(6) {
        0 => 0.0,
        1 => f * 0.5,
        2 => f * 2.0 + 1.0,
        3 => -f,
        4 => f + 0.37,
        _ => f32::from_bits(bits.wrapping_add(1)),
    };
    g.to_bits()
}

fn mutate(r: &mut Rng, key: &str, v: &mut Value) -> bool {
    if frozen(key) {
        return false;
    }
    match v {
        Value::Bool(b) => {
            *b = !*b;
            true
        }
        Value::Number(n) if n.as_i64().is_some_and(|x| x.abs() < 1000) => {
            let x = n.as_i64().unwrap();
            *v = Value::from([0, 1, x + 1, x - 1, x * 2][r.pick(5) as usize]);
            true
        }
        Value::String(s) if s.len() == 10 && s.starts_with("0x") => match u32::from_str_radix(&s[2..], 16) {
            Ok(bits) => {
                *s = format!("0x{:08x}", mutate_f32(r, bits));
                true
            }
            Err(_) => false,
        },
        // a quaternion: a mutated one is no rotation, and the hand and emitted sides normalise it differently
        Value::Array(a) if a.len() == 4 => false,
        Value::Array(a) => {
            let i = r.pick(a.len().max(1) as u64) as usize;
            a.get_mut(i).is_some_and(|x| mutate(r, key, x))
        }
        _ => false,
    }
}

/// `v` with 1-3 leaves of its args and `pre` node fields mutated; `None` when nothing is mutable.
fn mutant(v: &Vector, i: u64) -> Option<Vector> {
    let mut m = v.clone();
    let mut r = Rng::of(&v.src, i);
    let mut slots: Vec<(Option<usize>, String)> = m.args.keys().map(|k| (None, k.clone())).collect();
    for (n, node) in m.pre.nodes.iter().enumerate() {
        slots.extend(node.v.keys().map(|k| (Some(n), k.clone())));
    }
    slots.retain(|(_, k)| !frozen(k));
    if slots.is_empty() {
        return None;
    }
    let mut changed = Vec::new();
    for _ in 0..=r.pick(3) {
        let (n, k) = slots[r.pick(slots.len() as u64) as usize].clone();
        let map = match n {
            None => &mut m.args,
            Some(n) => &mut m.pre.nodes[n].v,
        };
        if let Some(val) = map.get_mut(&k) {
            if mutate(&mut r, &k, val) {
                changed.push(k);
            }
        }
    }
    // the mutated keys ride in `src` for the DIFF line (probe sets key on the part before `#`)
    m.src = format!("{} ~{}", m.src, changed.join(","));
    (!changed.is_empty()).then_some(m)
}

/// An `Observed`'s compared parts, each as its Debug text.
fn digest(o: &Observed) -> BTreeMap<&'static str, String> {
    BTreeMap::from([
        ("nodes", format!("{:?}", o.nodes)),
        ("destroyed", format!("{:?}", o.destroyed)),
        ("inv", format!("{:?}", o.inv)),
        ("statics", format!("{:?}", o.statics)),
        ("rng", format!("{:?}", o.rng)),
        ("ret", format!("{:?}", o.ret)),
        ("calls", format!("{:?}", o.calls)),
        ("this", format!("{:?}", o.this_node)),
        ("parts", format!("{:?}", o.parts)),
        ("msg", format!("{:?}", o.msg)),
        ("saves", format!("{:?}", o.saves)),
    ])
}

type Run = Result<BTreeMap<&'static str, String>, String>;

fn run_one(port: &dyn Port, v: &Vector, probed: &HashSet<String>) -> Run {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| port.run(v, probed))) {
        Err(_) => Err("panicked".into()),
        Ok(None) => Err("not ported".into()),
        Ok(Some(Err(why))) => Err(format!("skip: {why}")),
        Ok(Some(Ok(o))) if o.panicked => Err("panicked".into()),
        Ok(Some(Ok(o))) => Ok(digest(&o)),
    }
}

fn first_diff(a: &str, b: &str) -> String {
    let i = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count().saturating_sub(40);
    let at = |s: &str| s.chars().skip(i).take(160).collect::<String>();
    format!("hand …{} | emit …{}", at(a), at(b))
}

#[derive(Default)]
struct Row {
    agree: usize,
    agree_via: usize,
    diff: usize,
    one_panic: usize,
    skipped: usize,
    first: Option<String>,
}

#[test]
fn emit_fuzz() {
    let root = ServerPort::root();
    let base = root.join("data/vectors/server");
    let n: u64 = std::env::var("RSF_FUZZ_N").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let dirs: Vec<PathBuf> = match std::env::var("RSF_EMIT_DIRS") {
        Ok(d) => d.split_whitespace().map(|d| base.join(d)).collect(),
        Err(_) => std::fs::read_dir(&base).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect(),
    };
    let mut vectors = Vec::new();
    for d in &dirs {
        vectors.extend(load_dir(d).unwrap());
    }
    let mut probed: HashMap<(PathBuf, String), HashSet<String>> = HashMap::new();
    for v in &vectors {
        let set = probed.entry((v.dir.clone(), v.src.split('#').next().unwrap_or("").to_owned())).or_default();
        set.insert(v.f.clone());
        set.extend(v.calls.iter().map(|c| c.f.clone()));
    }
    let probe_of = |v: &Vector| &probed[&(v.dir.clone(), v.src.split('#').next().unwrap_or("").to_owned())];
    // each emitted fn's vector, then its mutants (`base` = the vector's index)
    let mut runs: Vec<(Vector, Option<usize>)> = Vec::new();
    for v in vectors.iter().filter(|v| rsf_server::emit::harness::get(&v.f).is_some()) {
        let base = runs.len();
        runs.push((v.clone(), None));
        runs.extend((0..n).filter_map(|i| mutant(v, i)).map(|m| (m, Some(base))));
    }
    // one bench at a time (each loads the map)
    let hand: Vec<Run> = {
        let port = ServerPort::new(&root);
        if let Some(why) = port.bench_error() {
            println!("no bench: {why}");
            return;
        }
        runs.iter().map(|(m, _)| run_one(&port, m, probe_of(m))).collect()
    };
    rsf_server::emit::harness::via_registry();
    let port = ServerPort::new(&root).with_emitted();
    let mut emit: Vec<(Run, bool)> = Vec::new();
    for (m, _) in &runs {
        let e = run_one(&port, m, probe_of(m));
        emit.push((e, !rsf_server::emit::harness::via_registry().is_empty()));
    }
    // a part the unmutated vector already disagrees on is emit_vectors' finding, not the fuzz's
    let disagree = |i: usize| -> HashSet<&'static str> {
        match (&hand[i], &emit[i].0) {
            (Ok(h), Ok(e)) => h.iter().filter(|(k, x)| e[*k] != **x).map(|(k, _)| *k).collect(),
            _ => HashSet::new(),
        }
    };
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mutants: Vec<usize> = (0..runs.len()).filter(|&i| runs[i].1.is_some()).collect();
    for &i in &mutants {
        let (m, base) = (&runs[i].0, runs[i].1.unwrap());
        let (h, (e, via)) = (&hand[i], &emit[i]);
        let (via, known) = (*via, disagree(base));
        let r = rows.entry(m.f.clone()).or_default();
        // a side that can't run the vector itself (a skip) leaves its mutants' runs unanchored
        if hand[base].is_err() || emit[base].0.is_err() {
            r.skipped += 1;
            continue;
        }
        match (h, e) {
            (Ok(h), Ok(e)) => match h.iter().find(|(k, x)| !known.contains(*k) && e[*k] != **x) {
                None if via => r.agree_via += 1,
                None => r.agree += 1,
                Some((k, x)) => {
                    r.diff += 1;
                    r.first.get_or_insert_with(|| format!("{} [{k}] {}", m.src, first_diff(x, &e[*k])));
                }
            },
            (Ok(_), Err(b)) | (Err(b), Ok(_)) if b == "panicked" => {
                r.one_panic += 1;
                let side = if h.is_err() { "hand" } else { "emit" };
                r.first.get_or_insert_with(|| format!("{} {side} panicked, the other ran", m.src));
            }
            _ => r.skipped += 1,
        }
    }
    let mut t = Row::default();
    for (f, r) in &rows {
        println!("{f}: agree {} (+{} via registry) diff {} one-sided panic {} skipped {}", r.agree, r.agree_via, r.diff, r.one_panic, r.skipped);
        (t.agree, t.agree_via, t.diff, t.one_panic, t.skipped) = (t.agree + r.agree, t.agree_via + r.agree_via, t.diff + r.diff, t.one_panic + r.one_panic, t.skipped + r.skipped);
    }
    for (f, r) in &rows {
        if let Some(d) = &r.first {
            println!("DIFF {f} ({} of {}): {d}", r.diff + r.one_panic, r.agree + r.agree_via + r.diff + r.one_panic);
        }
    }
    println!(
        "== emit fuzz: {} mutants of {} fns; agree {} (+{} via registry) diff {} one-sided panic {} skipped {}",
        mutants.len(),
        rows.len(),
        t.agree,
        t.agree_via,
        t.diff,
        t.one_panic,
        t.skipped
    );
}
