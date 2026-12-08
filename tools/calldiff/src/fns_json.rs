//! `trace.fns.json` beside ours' trace: the fns `+rsf.trace` armed, and each armed host's
//! `/// inlines:` callees (docs/net/replay/CALLDIFF.md § Inlined callees).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Deserialize;

use super::load::{Side, remove};

#[derive(Deserialize)]
struct FnsJson {
    armed: Vec<String>,
    /// host fn → the vanilla callees its body does itself.
    #[serde(default)]
    inlines: HashMap<String, Vec<String>>,
}

fn read(trace: &Path) -> Option<FnsJson> {
    serde_json::from_str(&std::fs::read_to_string(trace.with_file_name("trace.fns.json")).ok()?).ok()
}

/// The armed fns, else `None`.
pub fn armed(trace: &Path) -> Option<HashSet<String>> {
    read(trace).map(|f| f.armed.into_iter().collect())
}

/// The `inlines`, as (callee, host) pairs.
pub fn inlines(trace: &Path) -> HashSet<(String, String)> {
    read(trace).map_or_else(HashSet::new, |f| f.inlines.into_iter().flat_map(|(h, cs)| cs.into_iter().map(move |c| (c, h.clone()))).collect())
}

/// Drops vanilla's calls of a callee ours inlines into its caller (the nearest one not dropped
/// itself; their callees move up): ours made the call, untagged, inside the host.
pub fn drop_inlined(side: &mut Side, pairs: &HashSet<(String, String)>) {
    let callees: HashSet<&str> = pairs.iter().map(|p| p.0.as_str()).collect();
    for fr in side.frames.values_mut() {
        // entry order: a caller's verdict is in before its callees'
        let mut gone = vec![false; fr.calls.len()];
        for i in 0..fr.calls.len() {
            let f = &fr.calls[i].f;
            if !callees.contains(f.as_str()) {
                continue;
            }
            let mut at = fr.calls[i].parent;
            while let Some(p) = at.filter(|p| gone[*p]) {
                at = fr.calls[p].parent;
            }
            gone[i] = at.is_some_and(|p| pairs.contains(&(f.clone(), fr.calls[p].f.clone())));
        }
        remove(&mut fr.calls, &gone);
    }
}
