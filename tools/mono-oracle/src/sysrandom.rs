//! `sysrandom`: mscorlib's `System.Random` and `System.Guid`, run by the embedded Mono, against
//! rsf-unity's `dotnet_random` / `dotnet_guid`. Per seed: Random(seed) through a fixed call script
//! (Next, Next(max), Next(min,max) incl. the large-range path, NextDouble bits, NextBytes), then
//! `new Guid(bytes).ToString("N")` of that seed's 16 NextBytes (DetClock.NewGuid's shape). Also
//! NewGuid's version/variant bits on Mono's own guids.

use rsf_unity::dotnet_guid::Guid;
use rsf_unity::dotnet_random::DotnetRandom;

use crate::inputs::Rng;
use crate::mono::{Class, Mono, P};

#[derive(Debug, Clone, Copy)]
enum Op {
    Next,
    Max(i32),
    Range(i32, i32),
    Double,
    Bytes(usize),
}

/// Long enough to wrap the 56-slot array twice; every overload and both Next(min,max) paths.
fn script(full: bool) -> Vec<Op> {
    let mut s: Vec<Op> = (0..if full { 120 } else { 20 }).map(|_| Op::Next).collect();
    s.extend([Op::Max(0), Op::Max(1), Op::Max(100), Op::Max(i32::MAX), Op::Double, Op::Double]);
    s.extend([Op::Range(-5, 5), Op::Range(0, 0), Op::Range(i32::MIN, i32::MAX), Op::Range(-1, i32::MAX), Op::Range(i32::MIN, 0), Op::Range(i32::MIN, 1)]);
    s.extend([Op::Bytes(16), Op::Bytes(7), Op::Double]);
    s
}

fn seeds(n: u64) -> Vec<i32> {
    let mut v = vec![0, 1, -1, 2, i32::MIN, i32::MIN + 1, i32::MAX, i32::MAX - 1, 161_803_398, 161_803_399, -161_803_398, 161_803_397];
    // DetClock's seeds for DET_SEED 1: Random(seed + 7919 n), Guid Random(seed*31 + 104729 n)
    v.extend((1..=200).flat_map(|k: i32| [1i32.wrapping_add(7919i32.wrapping_mul(k)), 31i32.wrapping_add(104_729i32.wrapping_mul(k))]));
    let mut r = Rng::new(0x5eed);
    v.extend((0..n).map(|_| r.next() as i32)); // as-ok: random bits
    v
}

struct Api {
    random: Class,
    byte: Class,
    ctor: P,
    next0: P,
    next1: P,
    next2: P,
    double: P,
    bytes: P,
    guid_ctor: P,
    guid_str: P,
    new_guid: P,
}

impl Api {
    fn bind(m: &Mono) -> Result<Api, String> {
        let k = |n: &str| m.find_class(n).ok_or_else(|| format!("no {n}"));
        let (random, guid, byte) = (k("System.Random")?, k("System.Guid")?, k("System.Byte")?);
        let named = |c: Class, n: &str, p: i32| m.method_named(c, n, p).ok_or_else(|| format!("{n}/{p}"));
        // the one-parameter overload whose parameter is `param` (Byte[] vs Span`1, String vs IFormatProvider)
        let overload = |c: Class, n: &str, param: &str| {
            m.methods_named(c, n)
                .into_iter()
                .find(|&f| matches!(m.param_types(f).as_slice(), [t] if m.class_name(m.class_of_type(*t)) == param))
                .ok_or_else(|| format!("{n}({param})"))
        };
        Ok(Api {
            random,
            byte,
            ctor: named(random, ".ctor", 1)?,
            next0: named(random, "Next", 0)?,
            next1: named(random, "Next", 1)?,
            next2: named(random, "Next", 2)?,
            double: named(random, "NextDouble", 0)?,
            bytes: overload(random, "NextBytes", "Byte[]")?,
            guid_ctor: overload(guid, ".ctor", "Byte[]")?,
            guid_str: overload(guid, "ToString", "String")?,
            new_guid: named(guid, "NewGuid", 0)?,
        })
    }
}

fn int(m: &Mono, o: P) -> i64 {
    // SAFETY: o boxes an Int32.
    i64::from(unsafe { *(m.unbox(o) as *const i32) })
}

fn double_bits(m: &Mono, o: P) -> i64 {
    // SAFETY: o boxes a Double.
    unsafe { *(m.unbox(o) as *const f64) }.to_bits() as i64 // as-ok: bit pattern
}

fn byte_array(m: &Mono, a: &Api, n: usize) -> P {
    m.new_array(a.byte, n)
}

fn array_bytes(m: &Mono, arr: P) -> Vec<u8> {
    // SAFETY: arr is a live byte[]; its slots are contiguous.
    (0..m.array_len(arr)).map(|i| unsafe { *m.array_slot(arr, i) }).collect()
}

/// One op's result as comparable words: Mono's, then ours.
fn step(m: &Mono, a: &Api, obj: P, ours: &mut DotnetRandom, op: Op) -> Result<(Vec<i64>, Vec<i64>), String> {
    Ok(match op {
        Op::Next => (vec![int(m, m.invoke(a.next0, obj, &mut [])?)], vec![i64::from(ours.next())]),
        Op::Max(mut x) => (vec![int(m, m.invoke(a.next1, obj, &mut [(&raw mut x).cast()])?)], vec![i64::from(ours.next_max(x))]),
        Op::Range(mut lo, mut hi) => {
            let v = int(m, m.invoke(a.next2, obj, &mut [(&raw mut lo).cast(), (&raw mut hi).cast()])?);
            (vec![v], vec![i64::from(ours.next_range(lo, hi))])
        }
        Op::Double => (vec![double_bits(m, m.invoke(a.double, obj, &mut [])?)], vec![ours.next_double().to_bits() as i64]), // as-ok: bit pattern
        Op::Bytes(n) => {
            let arr = byte_array(m, a, n);
            m.invoke(a.bytes, obj, &mut [arr])?;
            let mut buf = vec![0u8; n];
            ours.next_bytes(&mut buf);
            (array_bytes(m, arr).into_iter().map(i64::from).collect(), buf.into_iter().map(i64::from).collect())
        }
    })
}

/// `new Guid(b).ToString("N")` in Mono.
fn mono_guid_n(m: &Mono, a: &Api, b: [u8; 16]) -> Result<String, String> {
    let arr = byte_array(m, a, 16);
    for (i, &x) in b.iter().enumerate() {
        // SAFETY: arr is a live byte[16].
        unsafe { *m.array_slot(arr, i) = x };
    }
    let mut g = [0u8; 16];
    m.invoke(a.guid_ctor, g.as_mut_ptr().cast(), &mut [arr])?;
    let s = m.invoke(a.guid_str, g.as_mut_ptr().cast(), &mut [m.new_string("N")])?;
    Ok(m.read_string(s))
}

fn new_random(m: &Mono, a: &Api, mut seed: i32) -> Result<P, String> {
    let obj = m.new_object(a.random)?.ptr();
    m.invoke(a.ctor, obj, &mut [(&raw mut seed).cast()])?;
    Ok(obj)
}

/// Mono's NewGuid already carries the version/variant bits: `new_v4` of its bytes is a no-op.
fn new_guid_bits(m: &Mono, a: &Api, n: usize) -> Result<usize, String> {
    let mut bad = 0;
    for _ in 0..n {
        let o = m.invoke(a.new_guid, std::ptr::null_mut(), &mut [])?;
        let mut b = [0u8; 16];
        // SAFETY: o boxes a 16-byte Guid.
        unsafe { std::ptr::copy_nonoverlapping(m.unbox(o), b.as_mut_ptr(), 16) };
        bad += usize::from(Guid::new_v4(b) != Guid(b) || b[7] >> 4 != 4 || b[8] >> 6 != 2);
    }
    Ok(bad)
}

/// `sysrandom [N]`: the edge and DetClock seeds plus N random ones (full script for the edges).
pub fn run(m: &Mono, n: u64) -> Result<bool, String> {
    let a = Api::bind(m)?;
    let all = seeds(n);
    let fixed = all.len() - n as usize; // as-ok: count
    let (mut calls, mut bad, mut guids, mut gbad, mut first) = (0usize, 0usize, 0usize, 0usize, None);
    for (i, &seed) in all.iter().enumerate() {
        let obj = new_random(m, &a, seed)?;
        let mut ours = DotnetRandom::new(seed);
        for op in script(i < fixed) {
            let (want, got) = step(m, &a, obj, &mut ours, op)?;
            calls += 1;
            if want != got {
                bad += 1;
                first.get_or_insert(format!("seed {seed} {op:?}: mono {want:?} ours {got:?}"));
            }
        }
        let mut b = [0u8; 16];
        DotnetRandom::new(seed).next_bytes(&mut b);
        let (want, got) = (mono_guid_n(m, &a, b)?, Guid::from_bytes(b).to_string_n());
        guids += 1;
        if want != got {
            gbad += 1;
            first.get_or_insert(format!("seed {seed} guid: mono {want} ours {got}"));
        }
        if i % 4096 == 4095 {
            m.unpin_all();
        }
    }
    let v4 = new_guid_bits(m, &a, 10_000)?;
    println!("{} System.Random: {} seeds, {calls} calls, {bad} mismatches", if bad == 0 { "ok  " } else { "DIFF" }, all.len());
    println!("{} System.Guid(byte[]).ToString(\"N\"): {guids} inputs, {gbad} mismatches", if gbad == 0 { "ok  " } else { "DIFF" });
    println!("{} System.Guid.NewGuid version/variant bits: 10000 guids, {v4} mismatches", if v4 == 0 { "ok  " } else { "DIFF" });
    if let Some(f) = first {
        println!("first: {f}");
    }
    Ok(bad == 0 && gbad == 0 && v4 == 0)
}
