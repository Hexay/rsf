//! `data/statediff-allow.toml`: world-state differences accepted, each with a one-line reason.
//! `prefab` is a short prefab name (`player`, `cupboard.tool.deployed`; default `*`), `path` a
//! grouped field path (`baseEntity.pos.x`, `storageBox.contents.contents[].amount`) or
//! `<missing>`/`<extra>`; a trailing `*` matches a prefix. `ulps` limits a float entry to that distance.
//! `root` (default `*`) is the short prefab of the record's root parent (itself when unparented).

use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Entry {
    #[serde(default = "any")]
    prefab: String,
    #[serde(default = "any")]
    root: String,
    path: String,
    ulps: Option<u64>,
    reason: String,
}

fn any() -> String {
    "*".into()
}

#[derive(Debug, Default, Deserialize)]
pub struct Allow {
    #[serde(default)]
    allow: Vec<Entry>,
}

fn matches(pattern: &str, s: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => s.starts_with(prefix),
        None => pattern == s,
    }
}

impl Allow {
    /// An absent file allows nothing.
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&s).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let a: Self = toml::from_str(s).map_err(|e| e.to_string())?;
        if let Some(e) = a.allow.iter().find(|e| e.reason.trim().is_empty()) {
            return Err(format!("allow entry {} {} has no reason", e.prefab, e.path));
        }
        Ok(a)
    }

    /// The reason a difference is accepted.
    pub fn reason(&self, prefab: &str, root: &str, path: &str, ulps: Option<u64>) -> Option<&str> {
        self.allow
            .iter()
            .find(|e| {
                matches(&e.prefab, prefab)
                    && matches(&e.root, root)
                    && matches(&e.path, path)
                    && e.ulps.is_none_or(|max| ulps.is_some_and(|u| u <= max))
            })
            .map(|e| e.reason.as_str())
    }
}
