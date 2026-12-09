//! The commands: recorded rows vs oracle/port, fuzz port vs oracle, cost per call, and the
//! float-evaluation check (does an f32-per-op runtime, CoreCLR-style, reproduce vanilla?).

use std::time::Instant;

use crate::inputs::Rng;
use crate::mono::{Mono, P};
use crate::oracle::Bound;
use crate::rows;

fn hex(w: &[u32]) -> String {
    w.iter().map(|x| format!("{x:08x}")).collect::<Vec<_>>().join(" ")
}

fn is_nan(w: u32) -> bool {
    f32::from_bits(w).is_nan()
}

/// Ordered-int distance between two f32 bit patterns.
fn ulps(a: u32, b: u32) -> u64 {
    let k = |w: u32| if w & 0x8000_0000 != 0 { -((w & 0x7fff_ffff) as i64) } else { w as i64 };
    k(a).abs_diff(k(b))
}

pub fn check(b: &Bound) -> bool {
    let rows = match rows::load(&b.case.rows) {
        Ok(r) => r,
        Err(e) => {
            println!("{:24} rows: {e}", b.case.name);
            return false;
        }
    };
    let (mut oracle_ok, mut port_ok, mut first) = (0, 0, None);
    for (i, o) in &rows {
        match b.eval(i) {
            Ok(v) if v == *o => oracle_ok += 1,
            got => {
                first.get_or_insert(format!("in {} vanilla {} oracle {got:?}", hex(i), hex(o)));
            }
        }
        port_ok += usize::from((b.case.port)(i) == *o);
    }
    println!("{:24} rows {:5}  oracle==vanilla {:5}  port==vanilla {:5}", b.case.name, rows.len(), oracle_ok, port_ok);
    if let Some(f) = first {
        println!("  first oracle miss: {f}");
    }
    oracle_ok == rows.len()
}

/// Port vs oracle on `n` generated inputs. Every bit difference fails, NaN payloads included; a
/// port panic agrees with a vanilla exception (ports panic where vanilla throws).
pub fn fuzz(b: &Bound, n: u64, seed: u64) -> bool {
    let mut r = Rng::new(0x6d6f_6e6f ^ seed.wrapping_mul(0x9e37_79b9));
    let (mut same, mut nan_only, mut throws, mut worst) = (0u64, 0u64, 0u64, 0u64);
    let mut shown = Vec::new();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for _ in 0..n {
        let input = b.case.inputs(&mut r);
        let port = std::panic::catch_unwind(|| (b.case.port)(&input)).ok();
        let (oracle, port) = match (b.eval(&input), port) {
            (Ok(o), Some(p)) => (o, p),
            (Err(_), None) => {
                throws += 1;
                continue;
            }
            (o, p) => {
                if shown.len() < 5 {
                    shown.push(format!("  in {}  vanilla {o:?}  port {}", hex(&input), p.map_or("panicked".into(), |p| hex(&p))));
                }
                continue;
            }
        };
        if oracle == port {
            same += 1;
            continue;
        }
        let diff: Vec<(u32, u32)> = oracle.iter().zip(&port).filter(|(a, b)| a != b).map(|(a, b)| (*a, *b)).collect();
        if diff.iter().all(|&(a, b)| is_nan(a) && is_nan(b)) {
            nan_only += 1;
            if nan_only == 1 {
                shown.push(format!("  nan bits: in {}  vanilla {}  port {}", hex(&input), hex(&oracle), hex(&port)));
            }
            continue;
        }
        worst = worst.max(diff.iter().map(|&(a, b)| ulps(a, b)).max().unwrap_or(0));
        if shown.len() < 5 {
            shown.push(format!("  in {}  vanilla {}  port {}", hex(&input), hex(&oracle), hex(&port)));
        }
    }
    std::panic::set_hook(hook);
    let bad = n - same - nan_only - throws;
    let verdict = if bad + nan_only == 0 { "ok" } else { "DIFF" };
    println!(
        "{verdict:4} {:24} fuzz {n}  equal {same}  both-throw {throws}  nan-bits {nan_only}  value/throw {bad} (max {worst} ulp)",
        b.case.name
    );
    shown.iter().for_each(|s| println!("{s}"));
    bad + nan_only == 0
}

pub fn bench(mono: &Mono, bound: &[Bound], n: u64) -> Result<bool, String> {
    let mut r = Rng::new(7);
    for b in bound {
        let inputs: Vec<Vec<u32>> = (0..1024).map(|_| b.case.inputs(&mut r)).collect();
        let t = Instant::now();
        for k in 0..n {
            std::hint::black_box(b.eval(&inputs[k as usize % inputs.len()]).ok());
        }
        let oracle = t.elapsed().as_nanos() as f64 / n as f64;
        let t = Instant::now();
        for k in 0..n {
            std::hint::black_box((b.case.port)(&inputs[k as usize % inputs.len()]));
        }
        let port = t.elapsed().as_nanos() as f64 / n as f64;
        println!("{:24} oracle {oracle:8.1} ns/call   port {port:6.1} ns/call", b.case.name);
    }
    if let Some(b) = bound.iter().find(|b| b.case.name == "repeat") {
        // SAFETY: Mono's unmanaged thunk for `float Repeat(float, float)`: native args, then MonoException**.
        let f: extern "C" fn(f32, f32, *mut P) -> f32 = unsafe { std::mem::transmute(mono.thunk(b.method())) };
        let mut exc: P = std::ptr::null_mut();
        let t = Instant::now();
        let mut acc = 0f32;
        for k in 0..n {
            acc += f(k as f32 * 0.37, 360.0, &mut exc);
        }
        std::hint::black_box(acc);
        println!("{:24} thunk  {:8.1} ns/call", "repeat", t.elapsed().as_nanos() as f64 / n as f64);
    }
    Ok(true)
}

fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo { lo } else if v > hi { hi } else { v }
}

/// Mathf's C# with every op rounded to f32, as CoreCLR's JIT evaluates `float` expressions.
fn single(name: &str, i: &[f32]) -> Option<f32> {
    let repeat = |t: f32, l: f32| clamp(t - (t / l).floor() * l, 0.0, l);
    Some(match name {
        "repeat" => repeat(i[0], i[1]),
        "delta_angle" => {
            let d = repeat(i[1] - i[0], 360.0);
            if d > 180.0 { d - 360.0 } else { d }
        }
        "smooth_step" => {
            let t = clamp(i[2], 0.0, 1.0);
            let t = -2.0 * t * t * t + 3.0 * t * t;
            i[1] * t + i[0] * (1.0 - t)
        }
        _ => return None,
    })
}

pub fn floatcheck(bound: &[Bound]) -> Result<bool, String> {
    let mut ok = true;
    for b in bound {
        let rows = rows::load(&b.case.rows)?;
        let (mut single_miss, mut oracle_miss, mut example) = (0, 0, None);
        for (i, o) in &rows {
            let f: Vec<f32> = i.iter().map(|&w| f32::from_bits(w)).collect();
            let Some(s) = single(b.case.name, &f) else { break };
            if s.to_bits() != o[0] {
                single_miss += 1;
                example.get_or_insert(format!("in {} vanilla {} f32-per-op {:08x}", hex(i), hex(o), s.to_bits()));
            }
            oracle_miss += usize::from(b.eval(i).ok().as_ref() != Some(o));
        }
        if single(b.case.name, &[0.0; 3]).is_none() {
            continue;
        }
        ok &= oracle_miss == 0;
        println!("{:24} rows {:5}  embedded-mono misses {oracle_miss}  f32-per-op misses {single_miss}", b.case.name, rows.len());
        if let Some(e) = example {
            println!("  e.g. {e}");
        }
    }
    Ok(ok)
}
