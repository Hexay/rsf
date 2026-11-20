//! `replay probes-gen --vectors <system>`: data/vector-probes/server/<system>.toml, one `save = true`
//! vector probe per fn, its keys read off the fn's `rsre packet` (research/port-harness-design.md §1):
//! `state` = non-saved simple instance fields of entities read, `graph` = entity-holding fields
//! read (one level through a non-entity holder), `statics` = static scalars ∪ convars read,
//! `rng` / `invokes` when the closure draws / touches invokes. docs/net/PROBES.md § Vectors.
//!
//! ```text
//! replay probes-gen --vectors <system> [--fns A.B,C.D] [--packets out/packets/26139947]
//!                   [--exclude data/vector-probes/server/exclude.txt] [--cap 200] [--out …/<system>.toml]
//! ```
//! Without `--fns`: the ported methods of `<packets>/<system>.json`. Each fn needs its own packet
//! (`task rsre -- packet 26139947 A.B,C.D`): its closure is the fn's, not the system's.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::Deserialize;

use crate::probes_gen::{canonical, excludes, glob};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Packet {
    build: String,
    methods: Vec<Method>,
    #[serde(default)]
    convars: Vec<Convar>,
    #[serde(default)]
    fields: Vec<Field>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Method {
    key: String,
    name: String,
    status: String,
    rng: std::collections::BTreeMap<String, u32>,
    convars: Vec<String>,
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
    saved: bool,
}

/// The probe keys for one fn's packet.
#[derive(Default, Debug, PartialEq)]
struct Keys {
    state: BTreeSet<String>,
    graph: BTreeSet<String>,
    statics: BTreeSet<String>,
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

/// Entity-holding fields go to `state` even when a Save reads them (a Save may read one only for
/// the network message, e.g. AutoTurret.target), unless the exclude file says the save rebuilds it.
fn keys(p: &Packet, ex: &Excludes) -> Keys {
    let fields: Vec<&Field> = p.fields.iter().filter(|f| !Excludes::any(&ex.all, &f.key)).collect();
    let mut k = Keys::default();
    for f in &fields {
        if f.is_static {
            if f.simple && f.item.is_none() {
                k.statics.insert(dotted(&f.key));
            }
            continue;
        }
        // An EntityRef encodes through its `uid`; a list of them through `*.uid`.
        let leaf = match f.item.as_deref() {
            Some(i) if i.starts_with("EntityRef") => format!("{}.*.uid", f.name),
            Some(_) => f.name.clone(),
            None => format!("{}{}", f.name, ref_suffix(&f.ty)),
        };
        if f.entity && f.simple && (!f.saved || f.edge) && !Excludes::any(&ex.state, &f.key) {
            k.state.insert(leaf.clone());
        }
        if !f.edge {
            continue;
        }
        if f.entity {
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
    k.rng = p.methods.iter().any(|m| !m.rng.is_empty());
    k.invokes = p.methods.iter().any(|m| {
        let n = m.name.rsplit('.').next().unwrap_or("");
        n.starts_with("Invoke") || n == "CancelInvoke" || n == "IsInvoking"
    });
    k
}

fn list(items: &BTreeSet<String>) -> String {
    let q: Vec<String> = items.iter().map(|s| format!("\"{s}\"")).collect();
    format!("[{}]", q.join(", "))
}

fn probe(fn_name: &str, k: &Keys, cap: u32) -> String {
    let mut s = format!("[[probe]]\nfn = \"{fn_name}\"\nsave = true\nclock = true\n");
    // the save keeps Euler angles only; the harness holds the real quaternion (vector/scope.rs)
    let mut state = k.state.clone();
    state.insert("transform.rotation".to_owned());
    for (name, items) in [("state", &state), ("graph", &k.graph), ("statics", &k.statics)] {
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
    _ = writeln!(s, "cap = {cap}\n");
    s
}

pub fn main(system: &str, args: &[(String, String)]) -> Result<(), String> {
    let get = |k: &str, d: &str| args.iter().rev().find(|a| a.0 == k).map_or(d.to_owned(), |a| a.1.clone());
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let load = |p: &str| -> Result<Packet, String> { serde_json::from_str(&read(p)?).map_err(|e| format!("{p}: {e}")) };
    let dir = get("packets", "out/packets/26139947");
    let excl_path = get("exclude", "data/vector-probes/server/exclude.txt");
    let excl = Excludes::parse(&std::fs::read_to_string(&excl_path).unwrap_or_default());
    let cap: u32 = get("cap", "200").parse().map_err(|_| "--cap: a count")?;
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
        let k = keys(&p, &excl);
        println!("{f}: state {} graph {} statics {} rng {} invokes {}", k.state.len(), k.graph.len(), k.statics.len(), k.rng, k.invokes);
        body.push_str(&probe(f, &k, cap));
        build = p.build;
    }
    let out = get("out", &format!("data/vector-probes/server/{system}.toml"));
    let head = format!(
        "# Generated by `replay probes-gen --vectors {system}` from {dir} (build {build}), {} fns. Do not edit:\n\
         # fix data/vector-probes/server/exclude.txt or the packet. docs/net/PROBES.md § Vectors.\n\n",
        fns.len()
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
