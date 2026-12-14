//! Vector-replay mode: [`MonoPort`] is an `rsf_vectors` Port whose "port" is vanilla itself. It
//! builds `pre` as managed objects ([`Graph`]), calls `v.f` with `v.args`, and reads back every
//! recorded path, the statics it set, and the return value. Callees are not observed: `calls`
//! echoes the vector's, so only state and return are checked.

use std::cell::Cell;
use std::collections::HashSet;

use rsf_unity::random;
use rsf_vectors::check::{Observed, Port};
use rsf_vectors::{Node, Vector};
use serde_json::{Map, Value};

use crate::faithful::{self, Gap};
use crate::graph::{Graph, NO_SETTER, field_addr};
use crate::mono::{Class, Mono, P};
use crate::reflect::Kind;
use crate::steplog;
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
    static RNG: Cell<random::State> = const { Cell::new(random::State([0; 4])) };
}

/// One draw on [`RNG`], logged as a stepdiff step (`steplog::DRAWS`) as its f32/i32 words.
fn draw<R: Copy>(name: &str, f: impl FnOnce(&mut random::State) -> R, words: impl FnOnce(R) -> Vec<u32>) -> R {
    let mut s = RNG.get();
    let out = f(&mut s);
    RNG.set(s);
    steplog::draw(name, &words(out));
    out
}

fn bits<const N: usize>(v: [f32; N]) -> Vec<u32> {
    v.map(f32::to_bits).to_vec()
}

extern "C" fn rand_value() -> f32 {
    draw("value", random::value, |x| vec![x.to_bits()])
}
extern "C" fn rand_range(min: f32, max: f32) -> f32 {
    draw("Range", |s| random::range(s, min, max), |x| vec![x.to_bits()])
}
extern "C" fn rand_range_int(min: i32, max: i32) -> i32 {
    draw("RandomRangeInt", |s| random::range_int(s, min, max), |x| vec![x as u32])
}
extern "C" fn rand_unit_circle(out: *mut [f32; 2]) {
    let v = draw("insideUnitCircle", random::inside_unit_circle, bits);
    // SAFETY: the managed `out Vector2`.
    unsafe { *out = v };
}
extern "C" fn rand_on_sphere(out: *mut [f32; 3]) {
    let v = draw("onUnitSphere", random::on_unit_sphere, bits);
    // SAFETY: the managed `out Vector3`.
    unsafe { *out = v };
}
extern "C" fn rand_in_sphere(out: *mut [f32; 3]) {
    let v = draw("insideUnitSphere", random::inside_unit_sphere, bits);
    // SAFETY: the managed `out Vector3`.
    unsafe { *out = v };
}
extern "C" fn rand_rotation(out: *mut [f32; 4]) {
    let v = draw("rotation", random::rotation, bits);
    // SAFETY: the managed `out Quaternion`.
    unsafe { *out = v };
}
extern "C" fn rand_init_state(seed: i32) {
    RNG.set(random::init_state(seed));
}
extern "C" fn rand_get_state(out: *mut [u32; 4]) {
    // SAFETY: the managed `out Random.State` (four ints).
    unsafe { *out = RNG.get().0 };
}
extern "C" fn rand_set_state(v: *const [u32; 4]) {
    // SAFETY: the managed `ref Random.State`.
    RNG.set(random::State(unsafe { *v }));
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
        ("UnityEngine.Random::get_value", rand_value as *const _),
        ("UnityEngine.Random::Range", rand_range as *const _),
        ("UnityEngine.Random::RandomRangeInt", rand_range_int as *const _),
        ("UnityEngine.Random::InitState", rand_init_state as *const _),
        ("UnityEngine.Random::GetRandomUnitCircle", rand_unit_circle as *const _),
        ("UnityEngine.Random::get_onUnitSphere_Injected", rand_on_sphere as *const _),
        ("UnityEngine.Random::get_insideUnitSphere_Injected", rand_in_sphere as *const _),
        ("UnityEngine.Random::get_rotation_Injected", rand_rotation as *const _),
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

/// The prefix of a replay error whose NRE lines up with owned fields `pre` never captured.
pub const PRE_INCOMPLETE: &str = "pre incomplete: ";

/// Null owned fields (a plain managed class: not a scene-held `UnityEngine.Object`, not a delegate)
/// within 3 references of a `pre` node, on objects the oracle made without their ctor
/// ([`crate::objects::raw`]) or of the NRE frame's type: state the probe graph didn't capture, as
/// `Type.a.b.field`. Prefab-set fields (`TreeEntity.treeAdditionPrefab`) are null even after a ctor.
fn null_owned(m: &Mono, objs: &[(&Node, P)], err: &str) -> Vec<String> {
    // `at TreeEntity.TryAddTreeAddition () [0x00008]`: the frame that threw, and the fields it loads
    let at = err.split(" at ").nth(1).and_then(|f| f.split(" (").next()).and_then(|f| f.rsplit_once('.'));
    let frame = at.map(|(t, _)| t.trim().to_owned());
    let loaded: HashSet<String> = at
        .and_then(|(t, meth)| m.find_class(t.trim()).map(|k| (k, meth)))
        .map(|(k, meth)| m.methods_named(k, meth).into_iter().flat_map(|f| m.fields_loaded(k, f)).collect())
        .unwrap_or_default();
    let uobj = m.find_class("UnityEngine.Object");
    let deleg = m.find_class("System.Delegate");
    // Graph::make's `net` is ctor-less on purpose: only its ID is ever read
    let net = m.find_class("Network.Networkable");
    let is = |k: Class, of: Option<Class>| of.is_some_and(|c| m.is_subclass(k, c));
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut frontier: Vec<(P, String)> = objs.iter().map(|(n, o)| (*o, n.ty.clone())).collect();
    for _ in 0..=3 {
        let mut next = Vec::new();
        for (o, path) in frontier {
            if !seen.insert(o as usize) || net.is_some_and(|n| m.class_of(o) == n) {
                continue;
            }
            // class_name is unqualified; the frame's type is namespace-qualified
            let own = frame.as_deref().and_then(|f| f.rsplit('.').next()) == Some(m.class_name(m.class_of(o)).as_str());
            let suspect = own || crate::objects::raw(o);
            for (name, f) in m.fields(m.class_of(o)) {
                let Kind::Ref(fk) = m.kind(f.ty) else { continue };
                if is(fk, deleg) {
                    continue;
                }
                let p = (Loc { owner: o, addr: field_addr(o, f.offset), ty: f.ty }).read_ptr();
                if p.is_null() {
                    if suspect && !is(fk, uobj) {
                        let rank = if own && loaded.contains(&name) { 0 } else if own { 1 } else { 2 };
                        out.push((rank, format!("{path}.{name}")));
                    }
                } else {
                    next.push((p, format!("{path}.{name}")));
                }
            }
        }
        frontier = next;
    }
    // the throwing method's loaded fields, then its type's other fields; 5 at most
    out.sort_by_key(|(rank, _)| *rank);
    let more = out.len().saturating_sub(5);
    let mut top: Vec<String> = out.into_iter().take(5).map(|(_, p)| p).collect();
    if more > 0 {
        top.push(format!("+{more} more"));
    }
    top
}

/// One run of vanilla.
pub struct Replay {
    /// The built state as read back before the call.
    pub before: Observed,
    pub after: Observed,
    /// Where the built state isn't the listed one (faithful.rs).
    pub gaps: Vec<Gap>,
    /// The fields naming entities past the probe's graph (standins.rs), each with its path.
    pub stand_ins: Vec<(String, String)>,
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

    /// Vanilla on `v.pre`.
    pub fn replay(&self, v: &Vector) -> Result<Replay, String> {
        self.replay_as(v, 0)
    }

    /// … its stand-ins holding `fill` (standins.rs).
    pub fn replay_as(&self, v: &Vector, fill: crate::standins::Fill) -> Result<Replay, String> {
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
            [f32_bits(clk.map(|c| &c.0)), f32_bits(clk.map(|c| &c.1)), f32_bits(v.pre.dt.as_ref().or(v.pre.s.get("UnityEngine.Time.deltaTime"))), f32_bits(fixed)],
            clk.map_or(0, |c| c.2 as i32),
        ));

        RNG.set(random::State(v.pre.rng.unwrap_or_default().map(|w| w as u32)));
        let mut g = Graph::new(m);
        g.fill = fill;
        g.around = v.pre.nodes.iter().filter_map(|n| m.find_class(&n.ty)).collect();
        let ih = g.singleton("InvokeHandler")?;
        g.link_static(ih, "profiler", "InvokeProfiler.update")?;
        let mut objs = Vec::new();
        for n in &v.pre.nodes {
            if n.part().is_some() {
                continue;
            }
            objs.push((n, g.spawn(&n.ty, n.id)?));
        }
        let mut parts = Vec::new();
        for n in &v.pre.nodes {
            let Some((host, at)) = n.part() else { continue };
            let h = g.node(host).ok_or_else(|| format!("part {at}: no host node {host}"))?;
            let o = g.spawn_part(h, at, &n.ty)?;
            parts.push((host, n.ty.as_str(), o));
            objs.push((n, o));
        }
        // a path that can't be built here isn't read back either: compared only if vanilla wrote it
        let mut unmodelled = Vec::new();
        // items (docs/net/PROBES.md § Vectors, items): by-value nodes by uid, the ItemDefinitions named
        for (n, o) in &objs {
            if n.id.is_none()
                && let Some(uid) = n.v.get("uid").and_then(serde_json::Value::as_u64)
            {
                g.by_uid.insert((n.ty.clone(), uid), *o);
            }
        }
        for id in crate::itemdefs::named(v) {
            match crate::itemdefs::build(&mut g, id) {
                Ok(d) => {
                    g.defs.insert(id, d);
                }
                Err(e) => unmodelled.push(format!("ItemDefinition {id}: {e}")),
            }
        }
        let index = |n: &Node| v.pre.nodes.iter().position(|p| std::ptr::eq(p, n)).unwrap_or_default();
        let mut writes = faithful::Writes::default();
        let mut readable = Vec::new();
        for (n, o) in &objs {
            if let Err(e) = crate::pose::prime(&mut g, *o, n) {
                unmodelled.push(format!("{}.transform: {}", n.ty, short(&e)));
            }
            let mut ok = serde_json::Map::new();
            for (path, val) in n.v.iter().filter(|(p, _)| !faithful::skipped(&format!("{}.{p}", n.ty))) {
                let set = g.set(*o, path, val);
                match if path == "healthFraction" { set.or_else(|e| crate::pose::health(&mut g, *o, n, val).map_err(|_| e)) } else { set } {
                    Err(e) if e.ends_with(NO_SETTER) => {
                        writes.computed.insert((Some(index(n)), path.clone()));
                        unmodelled.push(format!("{}.{path}: {}", n.ty, short(&e)));
                    }
                    Ok(()) => {
                        writes.done.insert((Some(index(n)), path.clone()));
                        ok.insert(path.clone(), Value::Null);
                    }
                    Err(e) => unmodelled.push(format!("{}.{path}: {}", n.ty, short(&e))),
                }
                g.file_stand_in(&format!("{}.", n.ty), path);
            }
            readable.push(ok);
        }
        let mut statics = Vec::new();
        for (key, val) in &v.pre.s {
            match g.set_static(key, val) {
                Ok(()) => {
                    writes.done.insert((None, key.clone()));
                    statics.push(key.clone());
                }
                Err(e) => unmodelled.push(format!("static {key}: {e}")),
            }
            g.file_stand_in("static ", key);
        }

        // a part's fn (PlayerMetabolism.RunMetabolism) records its host entity as `ent`
        let this = match v.ent {
            Some(id) => match parts.iter().find(|(h, t, _)| *h == id && *t == ty) {
                Some((_, _, o)) => *o,
                None => g.node(id).ok_or("no this node")?,
            },
            None => g.anon.unwrap_or(std::ptr::null_mut()),
        };
        let names = m.param_names(method);
        let types = m.param_types(method);
        let mut args = Vec::new();
        let mut built_args = Map::new();
        for (pn, t) in names.iter().zip(&types) {
            let val = v.args.get(pn).ok_or_else(|| format!("arg {pn} not recorded"))?;
            if m.is_byref(*t) {
                return Err(format!("byref arg {pn}"));
            }
            let size = m.type_size(*t).max(8);
            let buf: &'static mut [u64] = Box::leak(vec![0u64; size.div_ceil(8)].into_boxed_slice());
            let at = Loc { owner: std::ptr::null_mut(), addr: buf.as_mut_ptr().cast(), ty: *t };
            decode(m, &g, at, val).map_err(|e| format!("arg {pn}: {e}"))?;
            g.file_stand_in("arg ", pn);
            built_args.insert(pn.clone(), encode(m, &g, at));
            args.push(if matches!(m.kind(*t), Kind::Ref(_) | Kind::Str) { at.read_ptr() } else { at.addr.cast() });
        }
        crate::vport_spawn::prepare(&mut g, v)?;
        if let Err(e) = crate::vport_spawn::prime_manifest(m) {
            unmodelled.push(format!("GameManifest: {e}"));
        }
        let before = read_back(&mut g, &objs, &readable, &statics);
        let at: Vec<(usize, P)> = objs.iter().map(|(n, o)| (index(n), *o)).collect();
        let drawn = RNG.get();
        let gaps = faithful::gaps(&mut g, v, &at, &built_args, &writes);
        RNG.set(drawn);
        let out = m.invoke(method, this, &mut args).map_err(|e| {
            if std::env::var_os("RSF_ORACLE_TRACE").is_some() {
                eprintln!("{} threw: {e}", v.f);
            }
            let nulls = if e.contains("NullReferenceException") { null_owned(m, &objs, &e) } else { Vec::new() };
            if nulls.is_empty() {
                format!("vanilla threw: {}", short(&e))
            } else {
                format!("{PRE_INCOMPLETE}{} (vanilla threw: {})", nulls.join(", "), short(&e))
            }
        })?;
        let rt = m.return_type(method);
        let ret = match m.kind(rt) {
            Kind::Other(1) => None,
            Kind::Ref(_) | Kind::Str if out.is_null() => Some(Value::Null),
            Kind::Ref(_) => Some(encode_obj(m, &g, out)),
            Kind::Str => Some(Value::from(m.read_string(out))),
            _ => Some(encode(m, &g, Loc { owner: out, addr: m.unbox(out), ty: rt })),
        };

        let rng = v.pre.rng.map(|_| RNG.get().0.map(i64::from));
        let after = Observed { ret, rng, unmodelled, calls: v.calls.clone(), ..read_back(&mut g, &objs, &readable, &statics) };
        g.file_stand_in("", "(elsewhere)");
        Ok(Replay { before, after, gaps, stand_ins: std::mem::take(&mut g.stand_ins) })
    }

    pub fn observe(&self, v: &Vector) -> Result<Observed, String> {
        self.replay(v).map(|r| r.after)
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
