//! `replay probes-gen --vectors <system>`: data/vector-probes/server/<system>.toml, one `save = true`
//! vector probe per fn, its keys read off the fn's `rsre packet` (research/port-harness-design.md §1):
//! `state` = simple instance fields of entities read, `graph` = entity-holding fields
//! read (one level through a non-entity holder), `statics` = static scalars ∪ convars read,
//! `rng` / `invokes` when the closure draws / touches invokes. docs/net/PROBES.md § Vectors.
//!
//! ```text
//! replay probes-gen --vectors <system> [--fns A.B,C.D] [--packets out/packets/26139947]
//!                   [--exclude data/vector-probes/server/exclude.txt] [--include …/include.txt]
//!                   [--cap 200] [--max N] [--when '{ prefab = "player.prefab" }'] [--out …/<system>.toml]
//! ```
//! `--max N`: each probe's `max` (records per arm; passive capture, docs/net/PROBES.md § Passive capture).
//! `--when`: every probe's `when` (PROBES.md § When), verbatim: a hot fn records only the scenario's entities.
//! `--wide`: a probe whose closure rsre cut records a superset (probes_vectors_wide.rs).
//! Without `--fns`: the ported methods of `<packets>/<system>.json`. Each fn needs its own packet
//! (`task rsre -- packet 26139947 A.B,C.D`): its closure is the fn's, not the system's.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::Deserialize;

use crate::probes_gen::{canonical, excludes, glob};

#[path = "probes_vectors_parts.rs"]
mod parts;
use parts::{held, part_types};

#[path = "probes_vectors_include.rs"]
mod include;

#[path = "probes_vectors_wide.rs"]
mod wide;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Packet {
    build: String,
    methods: Vec<Method>,
    #[serde(default)]
    convars: Vec<Convar>,
    #[serde(default)]
    fields: Vec<Field>,
    /// Write-only fields (rsre `Written`): an entity-holding one is a graph edge too.
    #[serde(default)]
    written: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Method {
    key: String,
    name: String,
    status: String,
    rng: std::collections::BTreeMap<String, u32>,
    convars: Vec<String>,
    #[serde(default)]
    writes: Vec<String>,
    /// Callees outside Assembly-CSharp (`FacepunchBehaviour.Invoke`), as `Type.Method`.
    #[serde(default)]
    externals: Vec<String>,
    /// Where rsre's walk stopped (`frontier`, `shared`); null = followed.
    #[serde(default)]
    stop: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Convar {
    name: String,
    kind: String,
    member: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Field {
    key: String,
    name: String,
    #[serde(rename = "Type")]
    ty: String,
    item: Option<String>,
    #[serde(rename = "Static")]
    is_static: bool,
    entity: bool,
    edge: bool,
    simple: bool,
    /// A held class's base types (rsre FieldFacts); empty in packets from before it.
    #[serde(default)]
    bases: Vec<String>,
}

/// The probe keys for one fn's packet.
#[derive(Default, Debug, PartialEq)]
struct Keys {
    state: BTreeSet<String>,
    graph: BTreeSet<String>,
    statics: BTreeSet<String>,
    /// Static entity holders read (`MLRSRocket.serverList`): their entities join the walk.
    roots: BTreeSet<String>,
    /// include.txt `watch` paths only (values the default args skip).
    watch: BTreeSet<String>,
    rng: bool,
    invokes: bool,
}

fn owner(key: &str) -> &str {
    key.split_once("::").map_or(key, |(t, _)| t)
}

/// `Type/Nested::member` → `Type+Nested.member` (the tap resolves statics with Harmony's TypeByName).
fn dotted(key: &str) -> String {
    key.replace('/', "+").replace("::", ".")
}

fn ref_suffix(ty: &str) -> &'static str {
    if ty.starts_with("EntityRef") { ".uid" } else { "" }
}

/// Exclude-file globs: `state: <glob>` keeps a field out of `state` only, a bare glob out of everything.
struct Excludes {
    all: Vec<String>,
    state: Vec<String>,
}

impl Excludes {
    fn parse(text: &str) -> Self {
        let (state, all): (Vec<String>, Vec<String>) = excludes(text).into_iter().partition(|l| l.starts_with("state:"));
        Excludes { all, state: state.iter().map(|l| l["state:".len()..].trim().to_owned()).collect() }
    }

    fn any(globs: &[String], key: &str) -> bool {
        globs.iter().any(|g| glob(g, key))
    }
}

/// A packet type name in one spelling: `BradleyAPC/TargetInfo`, `BradleyAPC+TargetInfo` → `BradleyAPC.TargetInfo`.
fn type_name(t: &str) -> String {
    t.replace(['/', '+'], ".")
}

/// Saved fields go to `state` too (a Save may read one only for the network message, e.g.
/// AutoTurret.target), unless the exclude file says the save rebuilds it. Fields of [`part_types`] count as entity fields; so do the closure's write-only fields of
/// those and of entities, which the post snapshot must show.
fn keys(p: &Packet, ex: &Excludes, this_ty: &str) -> Keys {
    let fields: Vec<&Field> = p.fields.iter().filter(|f| !Excludes::any(&ex.all, &f.key)).collect();
    let (parts, edges) = part_types(&fields, this_ty);
    let mut k = Keys { graph: edges, ..Keys::default() };
    let read: BTreeSet<&str> = fields.iter().map(|f| f.key.as_str()).collect();
    let held = held(&fields, ex);
    // entity types: owners of entity fields, and what entity edges hold (`helicopterBase`)
    let entity_types: BTreeSet<&str> =
        fields.iter().filter(|f| f.entity).map(|f| owner(&f.key)).chain(fields.iter().filter(|f| f.edge && f.item.is_none()).map(|f| f.ty.as_str())).collect();
    for w in p.methods.iter().flat_map(|m| m.writes.iter()).filter(|w| !read.contains(w.as_str()) && !Excludes::any(&ex.all, w)) {
        let (ty, name) = w.split_once("::").unwrap_or(("", w));
        if Excludes::any(&ex.state, w) {
            continue;
        }
        if parts.contains(&type_name(ty)) || entity_types.contains(ty) {
            k.state.insert(name.to_owned());
            if let Some(f) = p.written.iter().find(|f| f.key == *w && f.edge && f.item.is_none()) {
                k.graph.insert(format!("{name}{}", ref_suffix(&f.ty)));
            }
        } else {
            // every holder of the type: which instance the closure reads isn't in the packet
            k.state.extend(held.iter().filter(|h| h.0 == ty).map(|(_, path)| format!("{path}.{name}")));
        }
    }
    for g in fields.iter().filter(|g| !g.is_static && g.simple && !g.edge && !Excludes::any(&ex.state, &g.key)) {
        k.state.extend(held.iter().filter(|h| h.0 == owner(&g.key)).map(|(_, path)| format!("{path}.{}", g.name)));
    }
    for f in &fields {
        if f.is_static {
            if f.edge && f.item.is_some() {
                k.roots.insert(dotted(&f.key));
            } else if f.simple && f.item.is_none() {
                k.statics.insert(dotted(&f.key));
            }
            continue;
        }
        let node = f.entity || parts.contains(&type_name(owner(&f.key)));
        // An EntityRef encodes through its `uid`; a list of them through `*.uid`.
        let leaf = match f.item.as_deref() {
            Some(i) if i.starts_with("EntityRef") => format!("{}.*.uid", f.name),
            Some(_) => f.name.clone(),
            None => format!("{}{}", f.name, ref_suffix(&f.ty)),
        };
        // saved ones too: a pre holds a save only when the record carried one (BallistaGun.aimDir)
        if node && f.simple && !Excludes::any(&ex.state, &f.key) {
            k.state.insert(leaf.clone());
        }
        if !f.edge {
            continue;
        }
        if node {
            k.graph.insert(leaf);
            continue;
        }
        let holder = owner(&f.key);
        for h in fields.iter().filter(|h| h.entity && !h.is_static) {
            // an array's `Type` is its element type too: test `Item` first
            if h.item.as_deref() == Some(holder) {
                k.graph.insert(format!("{}.*.{leaf}", h.name));
            } else if h.ty == holder {
                k.graph.insert(format!("{}.{leaf}", h.name));
            }
        }
    }
    let read: BTreeSet<&str> = p.methods.iter().flat_map(|m| m.convars.iter().map(String::as_str)).collect();
    for c in p.convars.iter().filter(|c| c.kind == "var" && read.contains(c.name.as_str())) {
        if !Excludes::any(&ex.all, &c.member) {
            k.statics.insert(dotted(&c.member));
        }
    }
    // a Unity property, not a field: NetworkPositionTick's input
    if p.methods.iter().any(|m| m.externals.iter().any(|e| e == "UnityEngine.Transform.get_hasChanged")) {
        k.state.insert("transform.hasChanged".to_owned());
    }
    // the save holds neither the scale nor (for the oracle) a usable position
    const POSE_READS: &[&str] = &["TransformPoint", "InverseTransformPoint", "get_lossyScale"];
    if p.methods.iter().any(|m| m.externals.iter().filter_map(|e| e.strip_prefix("UnityEngine.Transform.")).any(|e| POSE_READS.contains(&e))) {
        k.state.extend(["transform.position".to_owned(), "transform.localScale".to_owned()]);
    }
    k.rng = p.methods.iter().any(|m| !m.rng.is_empty());
    let invoke = |n: &str| n.starts_with("Invoke") || n == "CancelInvoke" || n == "IsInvoking";
    k.invokes = p.methods.iter().any(|m| {
        invoke(m.name.rsplit('.').next().unwrap_or(""))
            || m.externals.iter().filter_map(|e| e.strip_prefix("FacepunchBehaviour.")).any(invoke)
    });
    k
}

fn list(items: &BTreeSet<String>) -> String {
    let q: Vec<String> = items.iter().map(|s| format!("\"{s}\"")).collect();
    format!("[{}]", q.join(", "))
}

fn probe(fn_name: &str, k: &Keys, cap: u32, max: Option<u32>, when: Option<&str>) -> String {
    let mut s = format!("[[probe]]\nfn = \"{fn_name}\"\nsave = true\nclock = true\nret = true\n");
    // the save keeps Euler angles only; the harness holds the real quaternion (vector/scope.rs)
    let mut state = k.state.clone();
    state.insert("transform.rotation".to_owned());
    for (name, items) in [("state", &state), ("graph", &k.graph), ("statics", &k.statics), ("roots", &k.roots), ("watch", &k.watch)] {
        if !items.is_empty() {
            _ = writeln!(s, "{name} = {}", list(items));
        }
    }
    if k.rng {
        s.push_str("rng = true\n");
    }
    if k.invokes {
        s.push_str("invokes = true\n");
    }
    if let Some(w) = when {
        _ = writeln!(s, "when = {w}");
    }
    if let Some(m) = max {
        _ = writeln!(s, "max = {m}");
    }
    _ = writeln!(s, "cap = {cap}\n");
    s
}

/// The header's `# args:` line: what reproduces this file (tools/probes-regen.sh reads it back).
fn regen_args(fns: &[String], cap: u32, max: Option<u32>, when: Option<&str>, wide: bool) -> String {
    let mut s = format!("--fns {}", fns.join(","));
    if wide {
        s.push_str(" --wide");
    }
    if cap != 200 {
        _ = write!(s, " --cap {cap}");
    }
    if let Some(m) = max {
        _ = write!(s, " --max {m}");
    }
    if let Some(w) = when {
        _ = write!(s, " --when '{w}'");
    }
    s
}

pub fn main(system: &str, args: &[(String, String)]) -> Result<(), String> {
    let get = |k: &str, d: &str| args.iter().rev().find(|a| a.0 == k).map_or(d.to_owned(), |a| a.1.clone());
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let load = |p: &str| -> Result<Packet, String> { serde_json::from_str(&read(p)?).map_err(|e| format!("{p}: {e}")) };
    let dir = get("packets", "out/packets/26139947");
    let excl_path = get("exclude", "data/vector-probes/server/exclude.txt");
    let excl = Excludes::parse(&std::fs::read_to_string(&excl_path).unwrap_or_default());
    let incl_path = get("include", "data/vector-probes/server/include.txt");
    let incl = include::parse(&std::fs::read_to_string(&incl_path).unwrap_or_default()).map_err(|e| format!("{incl_path}: {e}"))?;
    let cap: u32 = get("cap", "200").parse().map_err(|_| "--cap: a count")?;
    let max: Option<u32> = args.iter().rev().find(|a| a.0 == "max").map(|a| a.1.parse().map_err(|_| "--max: a count")).transpose()?;
    let when = args.iter().rev().find(|a| a.0 == "when").map(|a| a.1.clone());
    let wide = args.iter().any(|a| a.0 == "wide");
    let fns: Vec<String> = match args.iter().rev().find(|a| a.0 == "fns") {
        Some((_, v)) => v.split(',').map(str::trim).filter(|f| !f.is_empty()).map(str::to_owned).collect(),
        None => {
            let sys = load(&format!("{dir}/{system}.json"))?;
            let set: BTreeSet<String> = sys.methods.iter().filter(|m| m.status == "ported").filter_map(|m| canonical(&m.key).ok()).collect();
            set.into_iter().collect()
        }
    };
    let missing: Vec<&str> = fns.iter().filter(|f| !std::path::Path::new(&format!("{dir}/{f}.json")).exists()).map(String::as_str).collect();
    if !missing.is_empty() {
        return Err(format!("no packet for {} fns; run: task rsre -- packet 26139947 {}", missing.len(), missing.join(",")));
    }
    let mut body = String::new();
    let mut build = String::new();
    for f in &fns {
        let p = load(&format!("{dir}/{f}.json"))?;
        let this_ty = f.rsplit_once('.').map_or("", |(t, _)| t);
        let mut k = keys(&p, &excl, &type_name(this_ty));
        include::apply(&incl, f, &mut k);
        if wide {
            let entity_this = p.fields.iter().any(|f| f.entity && !f.is_static && type_name(owner(&f.key)) == type_name(this_ty));
            wide::widen(&mut k, &p.methods, this_ty, entity_this);
        }
        println!("{f}: state {} graph {} statics {} rng {} invokes {}", k.state.len(), k.graph.len(), k.statics.len(), k.rng, k.invokes);
        body.push_str(&probe(f, &k, cap, max, when.as_deref()));
        build = p.build;
    }
    let out = get("out", &format!("data/vector-probes/server/{system}.toml"));
    let head = format!(
        "# Generated by `replay probes-gen --vectors {system}` from {dir} (build {build}), {} fns. Do not edit:\n\
         # fix data/vector-probes/server/exclude.txt, include.txt or the packet. docs/net/PROBES.md § Vectors.\n\
         # args: {}\n\n",
        fns.len(),
        regen_args(&fns, cap, max, when.as_deref(), wide)
    );
    if let Some(parent) = std::path::Path::new(&out).parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{out}: {e}"))?;
    }
    std::fs::write(&out, head + &body).map_err(|e| format!("{out}: {e}"))?;
    println!("{out}: {} probes", fns.len());
    Ok(())
}

#[cfg(test)]
#[path = "probes_vectors_tests.rs"]
mod tests;
