//! `data/fidelity/state-allow.toml`: accepted differences, each with a one-line reason.
//!
//! ```toml
//! [[allow]]
//! key = "materials.*|Core/Foliage.props._BaseColor"   # `*` matches any run of characters
//! kind = "value"        # optional: value | type | only_a | only_b | keywords
//! scene = "*"           # optional
//! reason = "uploaded linearised; see material::base_color_multiplier"
//! ```

use super::Finding;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Allow {
    pub key: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub scene: Option<String>,
    pub reason: String,
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
struct AllowFile {
    #[serde(default)]
    allow: Vec<Allow>,
}

pub fn parse(text: &str) -> Result<Vec<Allow>, String> {
    let f: AllowFile = toml::from_str(text).map_err(|e| e.to_string())?;
    if let Some(a) = f.allow.iter().find(|a| a.reason.trim().is_empty()) {
        return Err(format!("allow {}: every entry needs a reason", a.key));
    }
    Ok(f.allow)
}

/// A missing file is an empty list.
pub fn load(path: &Path) -> Result<Vec<Allow>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => parse(&t).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// `*` matches any run of characters (including none); everything else literally.
pub fn glob(pattern: &str, s: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, rest) = match parts.split_first() {
        Some(x) => x,
        None => return s.is_empty(),
    };
    let Some(mut tail) = s.strip_prefix(first) else { return false };
    let Some((last, middle)) = rest.split_last() else { return tail.is_empty() };
    for p in middle {
        match tail.find(p) {
            Some(i) => tail = &tail[i + p.len()..],
            None => return false,
        }
    }
    tail.len() >= last.len() && tail.ends_with(last)
}

/// Marks each finding an entry covers with that entry's reason.
pub fn apply(findings: &mut [Finding], list: &[Allow], scene: &str) {
    for f in findings {
        let hit = list.iter().find(|a| {
            glob(&a.key, &f.key)
                && a.kind.as_deref().is_none_or(|k| k == f.kind.label())
                && a.scene.as_deref().is_none_or(|p| glob(p, scene))
        });
        if let Some(a) = hit {
            f.allowed = Some(a.reason.clone());
        }
    }
}
