//! The allow-list (data/capdiff-allow.toml): `[[ignore]]` field paths whose values legitimately
//! vary (not compared; a default value is absent on the wire), and `[[allow]]` difference keys that are accepted. Every
//! entry needs a one-line `reason`. `*` in a key matches any run of characters.

use std::cell::Cell;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    ignore: Vec<RawEntry>,
    #[serde(default)]
    allow: Vec<RawEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    key: String,
    reason: String,
}

pub struct Entry {
    pub key: String,
    pub reason: String,
    pub used: Cell<u32>,
}

#[derive(Default)]
pub struct AllowList {
    pub ignore: Vec<Entry>,
    pub allow: Vec<Entry>,
}

impl AllowList {
    pub fn load(path: &str) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let raw: Raw = toml::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        let entries = |v: Vec<RawEntry>| -> Result<Vec<Entry>, String> {
            v.into_iter()
                .map(|e| {
                    let reason = e.reason.trim();
                    if reason.is_empty() || reason.contains('\n') {
                        return Err(format!("{path}: `{}` needs a one-line reason", e.key));
                    }
                    Ok(Entry {
                        key: e.key,
                        reason: reason.to_owned(),
                        used: Cell::new(0),
                    })
                })
                .collect()
        };
        Ok(Self {
            ignore: entries(raw.ignore)?,
            allow: entries(raw.allow)?,
        })
    }

    /// Whether the value at field `path` is exempt from comparison.
    pub fn ignored(&self, path: &str) -> bool {
        find(&self.ignore, path).is_some()
    }

    /// The reason a difference key is accepted, if it is.
    pub fn allowed(&self, key: &str) -> Option<&str> {
        find(&self.allow, key)
    }

    /// Entries that matched nothing: stale, or the divergence was fixed.
    pub fn unused(&self) -> impl Iterator<Item = &Entry> {
        self.ignore
            .iter()
            .chain(&self.allow)
            .filter(|e| e.used.get() == 0)
    }
}

fn find<'a>(entries: &'a [Entry], key: &str) -> Option<&'a str> {
    let e = entries.iter().find(|e| glob(&e.key, key))?;
    e.used.set(e.used.get() + 1);
    Some(&e.reason)
}

/// `*` matches any run of characters (including none); everything else is literal.
pub fn glob(pattern: &str, s: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return s.is_empty();
    };
    let Some(mut rest) = s.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for p in middle {
        match rest.find(p) {
            Some(i) => rest = &rest[i + p.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::glob;

    #[test]
    fn globs() {
        assert!(glob(
            "field owner.*.uid",
            "field owner.base_player.inventory.inv_main.uid"
        ));
        assert!(glob(
            "seq missing out RPCMessage *",
            "seq missing out RPCMessage x(own)"
        ));
        assert!(glob("exact", "exact"));
        assert!(!glob("exact", "exactly"));
        assert!(glob("a*b*c", "abc"));
        assert!(!glob("a*b*c", "acb"));
    }
}
