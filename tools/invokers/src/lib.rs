//! Vector invokers for the engine-free crates, generated from their sources: each `/// port:` fn
//! another crate can name is called with its params decoded from a vector, each other one is listed
//! with the reason it can't be. `crates/rsf-invoke`'s build script runs it; the crates themselves
//! carry nothing for it. docs/net/PROBES.md § Vectors.

mod emit;
mod index;
mod ports;
mod reads;
mod tree;
mod types;

use std::path::Path;

pub use emit::blocked;
pub use ports::Port;

/// The crates whose ports get invokers.
pub const CRATES: &[&str] = &["rsf-ai", "rsf-vehicle", "rsf-npc", "rsf-io", "rsf-nav", "rsf-deploy", "rsf-farm"];
/// Indexed for their types only.
const TYPES: &[&str] = &["rsf-physics", "rsf-unity"];

/// `last_dismount_time` → `lastDismountTime`; a leading `_` goes.
pub fn camel(s: &str) -> String {
    let mut out = String::new();
    for (i, part) in s.trim_start_matches("r#").split('_').filter(|p| !p.is_empty()).enumerate() {
        let mut c = part.chars();
        match c.next() {
            Some(f) if i > 0 => out.extend(f.to_uppercase()),
            Some(f) => out.push(f),
            None => {}
        }
        out.push_str(c.as_str());
    }
    out
}

pub struct Generated {
    pub krate: &'static str,
    pub source: String,
    pub ports: Vec<Port>,
}

/// Every crate's invokers; `root` = the checkout.
pub fn generate(root: &Path) -> Result<Vec<Generated>, String> {
    let mut ix = index::Index::default();
    for c in CRATES.iter().chain(TYPES) {
        ix.add(&c.replace('-', "_"), &root.join("crates").join(c))?;
    }
    ix.link();
    let types = types::Types::new(&ix);
    let methods = reads::Methods::new(&ix);
    let collect = ports::Collect { ix: &ix, types: &types, methods: &methods };
    let base = root.to_string_lossy();
    Ok(CRATES
        .iter()
        .map(|krate| {
            let ports = collect.of(&krate.replace('-', "_"), &base);
            let source = emit::Emit::new(&types).file(&ports);
            Generated { krate, source, ports }
        })
        .collect())
}
