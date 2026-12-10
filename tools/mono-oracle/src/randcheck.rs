//! `randcheck [N] [rand.jsonl]`: vanilla's managed `UnityEngine.Random` through the routed icalls
//! (vport.rs) on fixed seeds. State steps are checked against a vanilla rand log's own `s0 → s1`
//! records (one word drawn); the draws' values against rsf-unity, which has no vanilla record.

use std::path::Path;

use rsf_unity::random::{self, State};
use serde_json::Value;

use crate::cases::CORE;
use crate::mono::{Method, Mono};

struct Random<'m> {
    m: &'m Mono,
    get_state: Method,
    set_state: Method,
    value: Method,
    range_f: Method,
    range_i: Method,
    init: Method,
    in_sphere: Method,
}

impl<'m> Random<'m> {
    fn new(m: &'m Mono) -> Result<Self, String> {
        let k = m.class(CORE, "UnityEngine.Random")?;
        Ok(Self {
            m,
            get_state: m.method(k, "get_state")?,
            set_state: m.method(k, "set_state")?,
            value: m.method(k, "get_value")?,
            range_f: m.method(k, "Range(single,single)")?,
            range_i: m.method(k, "Range(int,int)")?,
            init: m.method(k, "InitState")?,
            in_sphere: m.method(k, "get_insideUnitSphere")?,
        })
    }

    fn call(&self, f: &Method, args: &mut [&mut [u8]], ret: &mut [u8]) -> Result<(), String> {
        self.m.call(f, std::ptr::null_mut(), args, ret)
    }

    fn set(&self, s: State) -> Result<(), String> {
        let mut a: Vec<u8> = s.0.iter().flat_map(|w| w.to_le_bytes()).collect();
        self.call(&self.set_state, &mut [&mut a], &mut [])
    }

    fn get(&self) -> Result<State, String> {
        let mut r = [0u8; 16];
        self.call(&self.get_state, &mut [], &mut r)?;
        Ok(State(std::array::from_fn(|i| u32::from_le_bytes(r[4 * i..4 * i + 4].try_into().unwrap_or_default()))))
    }

    fn words(&self, f: &Method, args: &mut [&mut [u8]], n: usize) -> Result<Vec<u32>, String> {
        let mut r = vec![0u8; 4 * n];
        self.call(f, args, &mut r)?;
        Ok(r.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap_or_default())).collect())
    }
}

/// splitmix64: the fixed seed stream.
fn mix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn run(m: &Mono, n: u64, log: &Path) -> Result<bool, String> {
    let r = Random::new(m)?;
    let mut bad = Vec::new();

    // vanilla's own transitions: a record whose s1 is s0 shifted by one word drew exactly once
    let text = std::fs::read_to_string(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let words = |v: &Value| v.as_array().filter(|a| a.len() == 4).map(|a| State(std::array::from_fn(|i| a[i].as_u64().unwrap_or_default() as u32)));
    let mut steps = 0;
    for rec in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let (Some(s0), Some(s1)) = (words(&rec["s0"]), words(&rec["s1"])) else { continue };
        if s1.0[..3] != s0.0[1..] || steps as u64 >= n {
            continue;
        }
        r.set(s0)?;
        r.words(&r.value, &mut [], 1)?;
        if r.get()? != s1 {
            bad.push(format!("state {:?}: vanilla → {:?}, ours → {:?}", s0.0, s1.0, r.get()?.0));
        }
        steps += 1;
    }

    // each API's value on fixed seeds, against rsf-unity's port
    let mut x = 0x5EED_u64;
    let mut seeds = 0;
    for _ in 0..n.min(10_000) {
        let s = State(std::array::from_fn(|_| mix(&mut x) as u32));
        let (a, b) = (f32::from_bits(mix(&mut x) as u32 & 0x4fff_ffff), f32::from_bits(mix(&mut x) as u32 & 0xcfff_ffff));
        let (i, j) = (mix(&mut x) as i32, mix(&mut x) as i32);
        let seed = mix(&mut x) as i32;
        let mut check = |name: &str, got: Vec<u32>, want: Vec<u32>| {
            if got != want {
                bad.push(format!("{name} on {:?}: vanilla {got:x?}, rsf-unity {want:x?}", s.0));
            }
        };
        let mut p = s;
        r.set(s)?;
        check("value", r.words(&r.value, &mut [], 1)?, vec![random::value(&mut p).to_bits()]);
        check("Range(float)", r.words(&r.range_f, &mut [&mut a.to_le_bytes(), &mut b.to_le_bytes()], 1)?, vec![random::range(&mut p, a, b).to_bits()]);
        check("Range(int)", r.words(&r.range_i, &mut [&mut i.to_le_bytes(), &mut j.to_le_bytes()], 1)?, vec![random::range_int(&mut p, i, j) as u32]);
        check("insideUnitSphere", r.words(&r.in_sphere, &mut [], 3)?, random::inside_unit_sphere(&mut p).map(f32::to_bits).to_vec());
        check("state after", r.get()?.0.to_vec(), p.0.to_vec());
        r.call(&r.init, &mut [&mut seed.to_le_bytes()], &mut [])?;
        check("InitState", r.get()?.0.to_vec(), random::init_state(seed).0.to_vec());
        seeds += 1;
    }

    for b in bad.iter().take(10) {
        println!("  {b}");
    }
    println!("randcheck: {steps} vanilla state steps ({}), {seeds} seeds × 6 checks; {} mismatches", log.display(), bad.len());
    Ok(bad.is_empty() && steps > 0)
}
