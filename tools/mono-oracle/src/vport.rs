//! Vector-replay mode: [`MonoPort`] is an `rsf_vectors` Port whose "port" is vanilla itself. It
//! builds `pre` as managed objects ([`Graph`]), calls `v.f` with `v.args`, and reads back every
//! recorded path, the statics it set, and the return value. Callees are not observed: `calls`
//! echoes the vector's, so only state and return are checked.

use std::cell::Cell;
use std::collections::HashSet;

use rsf_io::rng::UnityRandom;
use rsf_vectors::check::{Observed, Port};
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use crate::graph::Graph;
use crate::mono::{Mono, P};
use crate::reflect::Kind;
use crate::value::{Loc, decode, encode, encode_obj};

thread_local! {
    /// `[Time.time, realtimeSinceStartup, deltaTime, fixedDeltaTime]` bits and frameCount, from the vector.
    static CLOCK: Cell<([f32; 4], i32)> = const { Cell::new(([0.0; 4], 0)) };
}

extern "C" fn time() -> f32 {
    CLOCK.get().0[0]
}
extern "C" fn time_d() -> f64 {
    f64::from(CLOCK.get().0[0])
}
extern "C" fn realtime() -> f32 {
    CLOCK.get().0[1]
}
extern "C" fn realtime_d() -> f64 {
    f64::from(CLOCK.get().0[1])
}
extern "C" fn delta() -> f32 {
    CLOCK.get().0[2]
}
extern "C" fn fixed_delta() -> f32 {
    CLOCK.get().0[3]
}
extern "C" fn frame() -> i32 {
    CLOCK.get().1
}
thread_local! {
    /// `UnityEngine.Random.state`, seeded from the vector's `rng`.
    static RNG: Cell<UnityRandom> = const { Cell::new(UnityRandom { s: [0; 4] }) };
}

fn draw<R>(f: impl FnOnce(&mut UnityRandom) -> R) -> R {
    let mut r = RNG.get();
    let out = f(&mut r);
    RNG.set(r);
    out
}

extern "C" fn rand_range(min: f32, max: f32) -> f32 {
    draw(|r| r.range(min, max))
}
extern "C" fn rand_range_int(min: i32, max: i32) -> i32 {
    draw(|r| r.range_int(min, max))
}
extern "C" fn rand_get_state(out: *mut [u32; 4]) {
    // SAFETY: the managed `out Random.State` (four ints).
    unsafe { *out = RNG.get().s };
}
extern "C" fn rand_set_state(v: *const [u32; 4]) {
    // SAFETY: the managed `ref Random.State`.
    RNG.set(UnityRandom { s: unsafe { *v } });
}
extern "C" fn perlin(x: f32, y: f32) -> f32 {
    rsf_unity::perlin::perlin_noise(x, y)
}
extern "C" fn no_log() {}

extern "C" fn offset_of_instance_id() -> i32 {
    8
}
extern "C" fn main_thread() -> u8 {
    1
}

/// The engine calls vector replay needs beyond `icalls::install`: Time (from the vector's clock)
/// and `UnityEngine.Object`'s static-ctor queries.
pub fn install(m: &Mono) {
    let routes: &[(&str, *const std::ffi::c_void)] = &[
        ("UnityEngine.Time::get_time", time as *const _),
        ("UnityEngine.Time::get_timeAsDouble", time_d as *const _),
        ("UnityEngine.Time::get_realtimeSinceStartup", realtime as *const _),
        ("UnityEngine.Time::get_realtimeSinceStartupAsDouble", realtime_d as *const _),
        ("UnityEngine.Time::get_deltaTime", delta as *const _),
        ("UnityEngine.Time::get_fixedDeltaTime", fixed_delta as *const _),
        ("UnityEngine.Time::get_frameCount", frame as *const _),
        ("UnityEngine.Object::GetOffsetOfInstanceIDInCPlusPlusObject", offset_of_instance_id as *const _),
        ("UnityEngine.Object::CurrentThreadIsMainThread", main_thread as *const _),
        ("UnityEngine.Random::Range", rand_range as *const _),
        ("UnityEngine.Random::RandomRangeInt", rand_range_int as *const _),
        ("UnityEngine.Random::get_state_Injected", rand_get_state as *const _),
        ("UnityEngine.Random::set_state_Injected", rand_set_state as *const _),
        ("UnityEngine.Mathf::PerlinNoise", perlin as *const _),
        ("UnityEngine.DebugLogHandler::Internal_Log_Injected", no_log as *const _),
        ("UnityEngine.DebugLogHandler::Internal_LogException_Injected", no_log as *const _),
    ];
    for (n, f) in routes {
        m.icall(n, *f);
    }
}

pub struct MonoPort<'m> {
    pub m: &'m Mono,
    /// Only these fns (empty: all).
    pub only: Vec<String>,
}

fn f32_bits(v: Option<&Value>) -> f32 {
    v.and_then(Value::as_str).and_then(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()).map_or(0.0, f32::from_bits)
}

impl MonoPort<'_> {
    pub fn wants(&self, f: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|o| f == o || f.starts_with(&format!("{o}.")))
    }

    /// Vanilla on `v.pre`: the built state as read back before the call, and the result after.
    pub fn replay(&self, v: &Vector) -> Result<(Observed, Observed), String> {
        let m = self.m;
        if std::env::var_os("RSF_ORACLE_TRACE").is_some() {
            eprintln!("run {} [{}]", v.f, v.src);
        }
        let (ty, name) = v.f.rsplit_once('.').ok_or("fn has no type")?;
        let k = m.find_class(ty).ok_or_else(|| format!("no class {ty}"))?;
        // the overload whose parameters were all recorded (args may also carry `watch` paths), widest first
        let method = m
            .methods_named(k, name)
            .into_iter()
            .rev()
            .filter(|&c| m.param_names(c).iter().all(|p| v.args.contains_key(p)))
            .max_by_key(|&c| m.param_names(c).len())
            .ok_or_else(|| format!("no overload {name} over the recorded args"))?;
        let fixed = v.pre.s.get("UnityEngine.Time.fixedDeltaTime");
        let clk = v.pre.clk.as_ref();
        CLOCK.set((
            [f32_bits(clk.map(|c| &c.0)), f32_bits(clk.map(|c| &c.1)), f32_bits(v.pre.dt.as_ref()), f32_bits(fixed)],
            clk.map_or(0, |c| c.2 as i32),
        ));

        RNG.set(UnityRandom { s: v.pre.rng.unwrap_or_default().map(|w| w as u32) });
        let mut g = Graph::new(m);
        let ih = g.singleton("InvokeHandler")?;
        g.link_static(ih, "profiler", "InvokeProfiler.update")?;
        let mut objs = Vec::new();
        for n in &v.pre.nodes {
            if n.part().is_some() {
                continue;
            }
            objs.push((n, g.spawn(&n.ty, n.id)?));
        }
        // a path that can't be built here isn't read back either: compared only if vanilla wrote it
        let mut unmodelled = Vec::new();
        let mut readable = Vec::new();
        for (n, o) in &objs {
            let mut ok = serde_json::Map::new();
            for (path, val) in &n.v {
                match g.set(*o, path, val) {
                    Ok(()) => {
                        ok.insert(path.clone(), Value::Null);
                    }
                    Err(e) => unmodelled.push(format!("{}.{path}: {}", n.ty, short(&e))),
                }
            }
            readable.push(ok);
        }
        let mut statics = Vec::new();
        for (key, val) in &v.pre.s {
            match g.set_static(key, val) {
                Ok(()) => statics.push(key.clone()),
                Err(e) => unmodelled.push(format!("static {key}: {e}")),
            }
        }

        let this = match v.ent {
            Some(id) => g.node(id).ok_or("no this node")?,
            None => g.anon.unwrap_or(std::ptr::null_mut()),
        };
        let names = m.param_names(method);
        let types = m.param_types(method);
        let mut args = Vec::new();
        for (pn, t) in names.iter().zip(&types) {
            let val = v.args.get(pn).ok_or_else(|| format!("arg {pn} not recorded"))?;
            if m.is_byref(*t) {
                return Err(format!("byref arg {pn}"));
            }
            let size = m.type_size(*t).max(8);
            let buf: &'static mut [u64] = Box::leak(vec![0u64; size.div_ceil(8)].into_boxed_slice());
            let at = Loc { owner: std::ptr::null_mut(), addr: buf.as_mut_ptr().cast(), ty: *t };
            decode(m, &g, at, val).map_err(|e| format!("arg {pn}: {e}"))?;
            args.push(if matches!(m.kind(*t), Kind::Ref(_) | Kind::Str) { at.read_ptr() } else { at.addr.cast() });
        }
        let before = read_back(&mut g, &objs, &readable, &statics);
        let out = m.invoke(method, this, &mut args).map_err(|e| {
            if std::env::var_os("RSF_ORACLE_TRACE").is_some() {
                eprintln!("{} threw: {e}", v.f);
            }
            format!("vanilla threw: {}", short(&e))
        })?;
        let rt = m.return_type(method);
        let ret = match m.kind(rt) {
            Kind::Other(1) => None,
            Kind::Ref(_) | Kind::Str if out.is_null() => Some(Value::Null),
            Kind::Ref(_) => Some(encode_obj(m, &g, out)),
            Kind::Str => Some(Value::from(m.read_string(out))),
            _ => Some(encode(m, &g, Loc { owner: out, addr: m.unbox(out), ty: rt })),
        };

        let rng = v.pre.rng.map(|_| RNG.get().s.map(i64::from));
        let after = Observed { ret, rng, unmodelled, calls: v.calls.clone(), ..read_back(&mut g, &objs, &readable, &statics) };
        Ok((before, after))
    }

    pub fn observe(&self, v: &Vector) -> Result<Observed, String> {
        self.replay(v).map(|(_, after)| after)
    }
}

/// Every built path and static, read back through the same encoding.
fn read_back(g: &mut Graph, objs: &[(&Node, P)], readable: &[Map<String, Value>], statics: &[String]) -> Observed {
    let mut obs = Observed::default();
    for ((n, o), paths) in objs.iter().zip(readable) {
        let fields = g.read_node(*o, paths);
        match n.id {
            Some(id) => {
                obs.nodes.insert(id, fields);
            }
            None => obs.this_node = Some(fields),
        }
    }
    for key in statics {
        let val = g.get_static(key);
        obs.statics.insert(key.clone(), val);
    }
    obs
}

/// An exception's type and the frame that threw, for tallying skip reasons.
pub fn short(e: &str) -> String {
    let mut s: String = e.split(" | ").take(2).collect::<Vec<_>>().join(" ");
    s.truncate(160);
    s
}

impl Port for MonoPort<'_> {
    fn run(&self, v: &Vector, _probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        if !self.wants(&v.f) {
            return None;
        }
        Some(self.observe(v))
    }
}
