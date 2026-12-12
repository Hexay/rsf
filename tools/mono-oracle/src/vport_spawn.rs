//! The spawn idiom with no engine behind it: rsre steptrace turns a traced method's `CreateEntity`,
//! `Spawn` and `SendNetworkUpdate[Immediate]` calls into `RsfSpawn::<Type>_<Method>` InternalCalls
//! (tools/rsre/StepTrace/SpawnStubs.cs). `CreateEntity(path, …)` answers with a stand-in of the
//! prefab's entity type: the vector's post node the call created (same net id), else a fresh one.
//! `Spawn` / `SendNetworkUpdate` on a stand-in do nothing; on any other entity they run vanilla's.
//! [inferred] the stand-in's transform starts at the origin: `pos`/`rot` aren't applied.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::OnceLock;

use rsf_vectors::Vector;

use crate::engine::with_mono;
use crate::graph::Graph;
use crate::mono::{Mono, P};

thread_local! {
    /// Stand-ins for the post nodes the call created, in post order; CreateEntity takes them.
    static CREATED: RefCell<Vec<P>> = const { RefCell::new(Vec::new()) };
    static STANDINS: RefCell<HashSet<usize>> = RefCell::new(HashSet::new());
}

/// Before the call: a stand-in per post node absent from `pre` (alive), carrying its net id.
pub fn prepare(g: &mut Graph, v: &Vector) -> Result<(), String> {
    let pre: HashSet<u64> = v.pre.nodes.iter().filter_map(|n| n.id).collect();
    let mut made = Vec::new();
    for n in v.post.nodes.iter().filter(|n| !n.destroyed) {
        let Some(id) = n.id.filter(|id| !pre.contains(id)) else { continue };
        made.push(g.spawn(&n.ty, Some(id))?);
    }
    STANDINS.with(|s| *s.borrow_mut() = made.iter().map(|o| *o as usize).collect());
    CREATED.with(|c| *c.borrow_mut() = made);
    Ok(())
}

/// `GameManifest.Current` / `GUIDToPath` load the manifest through `FileSystem.Load`, which has no
/// asset system here: once per process, `loadedManifest` gets a stand-in and `guidToPath` the
/// guid → path rows of out/truth's manifest dump (prefabs.json). Err: no dump, or no GameManifest.
pub fn prime_manifest(m: &Mono) -> Result<(), String> {
    static DONE: OnceLock<Result<(), String>> = OnceLock::new();
    DONE.get_or_init(|| {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947/prefabs.json");
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let dump: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let k = m.find_class("GameManifest").ok_or("no GameManifest")?;
        m.class_init(k)?;
        let o = m.instance(k, false)?;
        crate::engine::adopt(m, o);
        m.pin(o);
        let loaded = m.field(k, "loadedManifest").filter(|f| f.is_static).ok_or("no GameManifest.loadedManifest")?;
        m.static_value(&loaded, &mut (o as usize).to_ne_bytes(), true)?;
        let map = m.field(k, "guidToPath").filter(|f| f.is_static).ok_or("no GameManifest.guidToPath")?;
        let mut bytes = [0u8; 8];
        m.static_value(&map, &mut bytes, false)?;
        let dict = usize::from_ne_bytes(bytes) as P;
        if dict.is_null() {
            return Err("GameManifest.guidToPath is null".into());
        }
        let add = m.methods_named(m.class_of(dict), "Add").into_iter().find(|&f| m.param_names(f).len() == 2).ok_or("no Dictionary.Add")?;
        for row in dump["prefabProperties"].as_array().into_iter().flatten() {
            let (Some(guid), Some(name)) = (row["guid"].as_str(), row["name"].as_str()) else { continue };
            m.invoke(add, dict, &mut [m.new_string(guid), m.new_string(name)])?;
        }
        Ok(())
    })
    .clone()
}

/// out/truth's prefab path (lowercase) → entity type; empty without a truth extract.
fn prefab_types() -> &'static HashMap<String, String> {
    static T: OnceLock<HashMap<String, String>> = OnceLock::new();
    T.get_or_init(|| {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947/entities.json");
        let Ok(text) = std::fs::read_to_string(p) else { return HashMap::new() };
        let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_default();
        rows.iter()
            .filter_map(|r| Some((r["path"].as_str()?.to_lowercase(), r["type"].as_str()?.to_owned())))
            .collect()
    })
}

fn create(m: &Mono, path: &str) -> P {
    let ty = prefab_types().get(&path.to_lowercase()).cloned();
    let want = ty.as_deref().and_then(|t| m.find_class(t));
    let taken = CREATED.with(|c| {
        let mut c = c.borrow_mut();
        let at = c.iter().position(|&o| want.is_none_or(|k| m.is_subclass(m.class_of(o), k)))?;
        Some(c.remove(at))
    });
    if let Some(o) = taken {
        return o;
    }
    let Some(k) = want.or_else(|| m.find_class("BaseEntity")) else { return std::ptr::null_mut() };
    let Ok(o) = m.instance(k, false) else { return std::ptr::null_mut() };
    crate::engine::adopt(m, o);
    STANDINS.with(|s| s.borrow_mut().insert(o as usize));
    o
}

#[repr(C)]
struct V3([f32; 3]);
#[repr(C)]
struct Q([f32; 4]);

extern "C" fn create_entity(_gm: P, path: P, _pos: V3, _rot: Q, _active: u8) -> P {
    if path.is_null() {
        return std::ptr::null_mut();
    }
    with_mono(|m| create(m, &m.read_string(path))).unwrap_or(std::ptr::null_mut())
}

/// Vanilla's `name` (`argc` args) on a real entity; nothing on a stand-in.
fn through(o: P, name: &str, args: &mut [P]) {
    if o.is_null() || STANDINS.with(|s| s.borrow().contains(&(o as usize))) {
        return;
    }
    with_mono(|m| {
        let k = m.class_of(o);
        if let Some(f) = m.methods_named(k, name).into_iter().find(|&f| m.param_names(f).len() == args.len()) {
            let _ = m.invoke(f, o, args);
        }
    });
}

extern "C" fn spawn(o: P) {
    through(o, "Spawn", &mut []);
}

extern "C" fn send_update(o: P, queue: i32) {
    let mut q = queue;
    through(o, "SendNetworkUpdate", &mut [(&raw mut q).cast()]);
}

extern "C" fn send_update_now(o: P, queue: i32) {
    let mut q = queue;
    through(o, "SendNetworkUpdateImmediate", &mut [(&raw mut q).cast()]);
}

pub fn install(m: &Mono) {
    let routes: &[(&str, *const c_void)] = &[
        ("RsfSpawn::GameManager_CreateEntity", create_entity as *const _),
        ("RsfSpawn::BaseNetworkable_Spawn", spawn as *const _),
        ("RsfSpawn::BaseNetworkable_SendNetworkUpdate", send_update as *const _),
        ("RsfSpawn::BaseNetworkable_SendNetworkUpdateImmediate", send_update_now as *const _),
    ];
    for (n, f) in routes {
        m.icall(n, *f);
    }
}
