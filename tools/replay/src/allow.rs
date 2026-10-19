//! `data/replay-allow.toml`: response differences accepted per action, each with a one-line
//! reason. `key` is a response key (`rpc updatemodifiers(own)`; a trailing `*` matches a prefix),
//! `action` optionally limits it to one action label (`rpc requestrespawninformation`).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Entry {
    key: String,
    action: Option<String>,
    reason: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct AllowList {
    #[serde(default)]
    allow: Vec<Entry>,
}

impl AllowList {
    pub fn load(path: &str) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let list: Self = toml::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        if let Some(e) = list.allow.iter().find(|e| e.reason.trim().is_empty()) {
            return Err(format!("{path}: allow entry {} has no reason", e.key));
        }
        Ok(list)
    }

    fn matches(e: &Entry, action: &str, key: &str) -> bool {
        let key_ok = match e.key.strip_suffix('*') {
            Some(prefix) => key.starts_with(prefix),
            None => e.key == key,
        };
        key_ok && e.action.as_deref().is_none_or(|a| a == action)
    }

    /// Removes the allowed keys from `keys`; returns them with their reasons.
    pub fn take(&self, action: &str, keys: &mut Vec<String>, which: &str) -> Vec<String> {
        let mut out = Vec::new();
        keys.retain(|k| match self.allow.iter().find(|e| Self::matches(e, action, k)) {
            Some(e) => {
                out.push(format!("{which} {k} — {}", e.reason));
                false
            }
            None => true,
        });
        out
    }
}
