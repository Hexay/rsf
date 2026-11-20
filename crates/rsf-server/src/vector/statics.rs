//! Statics vectors carry that ours holds as constants, and the ones the harness leaves out:
//! `data/vector-probes/server/exclude.txt`'s bare `Type::field` globs, which also cover vectors
//! captured before an exclude was added.

use std::path::Path;

use crate::probe::{V, inventory};
use crate::watch::Static;

/// The exclude file's globs, `state:` prefixes dropped (for the harness both mean "not compared").
#[derive(Debug, Default)]
pub struct Excludes(Vec<String>);

impl Excludes {
    pub fn load(root: &Path) -> Self {
        let text = std::fs::read_to_string(root.join("data/vector-probes/server/exclude.txt")).unwrap_or_default();
        let globs = text
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .map(|l| l.strip_prefix("state:").unwrap_or(l).trim())
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        Self(globs)
    }

    /// Static `Ns.Type.field` against the globs' `Ns.Type::field`.
    pub fn static_excluded(&self, path: &str) -> bool {
        let Some((ty, field)) = path.rsplit_once('.') else { return false };
        let key = format!("{ty}::{field}");
        self.0.iter().any(|g| glob(g, &key))
    }

    /// A node's field key: by field name alone (a node is the concrete type, not the declaring
    /// one), so only globs naming one type and a field count; `EntityRef*::*` or a static
    /// class's `Profiler::*` would cover every field.
    pub fn field_excluded(&self, key: &str) -> bool {
        self.0
            .iter()
            .filter_map(|g| g.split_once("::"))
            .any(|(ty, f)| !ty.contains('*') && !f.trim_matches('*').is_empty() && glob(f, key))
    }
}

/// `*` matches any run of characters.
fn glob(pat: &str, s: &str) -> bool {
    match pat.split_once('*') {
        None => pat == s,
        Some((head, tail)) => {
            let Some(rest) = s.strip_prefix(head) else { return false };
            (0..=rest.len()).filter(|&i| rest.is_char_boundary(i)).any(|i| glob(tail, &rest[i..]))
        }
    }
}

inventory::submit! {
    // ours runs no game mode (vanilla's default)
    Static { path: "BaseGameMode.svActiveGameMode", read: |_| V::Null, set: None }
}

inventory::submit! {
    // a plain static, not a convar: ours has no Unity navmesh path (rsf-ai `agent`)
    Static { path: "ConVar.AI.useUnityNavmesh", read: |_| V::Bool(false), set: None }
}

inventory::submit! {
    Static {
        path: "StringPool.closest",
        read: |w| V::Int(w.resource::<crate::truth::StringPool>().get("closest").into()),
        set: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statics_match_type_globs() {
        let ex = Excludes(vec!["Facepunch.Rust.Profiling.EntityProfiler::*".into(), "ConVar.Server::netcachesize".into()]);
        assert!(ex.static_excluded("Facepunch.Rust.Profiling.EntityProfiler.killed"));
        assert!(ex.static_excluded("ConVar.Server.netcachesize"));
        assert!(!ex.static_excluded("ConVar.Server.savecachesize"));
        let ex = Excludes(vec!["EntityRef*::*".into(), "A.Profiler::*".into(), "BaseCombatEntity::startHealth".into()]);
        assert!(ex.field_excluded("startHealth") && !ex.field_excluded("pendingWork"));
        assert!(glob("a*c*", "abcd") && !glob("a*c", "abcd"));
    }
}
