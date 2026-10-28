//! `data/fuzz-allow.toml`: signatures that are vanilla's behaviour, not our bugs. Each entry
//! needs a one-line reason. Panics and aborts are never allowed.

use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct Entry {
    sig: String,
    reason: String,
}

#[derive(Deserialize, Default)]
struct File {
    #[serde(default)]
    allow: Vec<Entry>,
}

static ALLOWED: OnceLock<HashSet<String>> = OnceLock::new();

pub fn load(p: &Path) -> Result<(), String> {
    let f: File = match std::fs::read_to_string(p) {
        Ok(s) => toml::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))?,
        Err(_) => File::default(),
    };
    if let Some(e) = f.allow.iter().find(|e| e.reason.trim().is_empty() || e.sig.starts_with("panic") || e.sig.starts_with("abort")) {
        return Err(format!("{}: {:?} needs a reason and cannot be a panic or abort", p.display(), e.sig));
    }
    _ = ALLOWED.set(f.allow.into_iter().map(|e| e.sig).collect());
    Ok(())
}

pub fn allowed(sig: &str) -> bool {
    ALLOWED.get().is_some_and(|s| s.contains(sig))
}
