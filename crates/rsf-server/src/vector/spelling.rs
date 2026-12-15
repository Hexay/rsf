//! A vector's method under another spelling of a port's tag, for a vector no tag matches as spelled:
//! the namespace (`Rust.Modular.EngineStorage.OnModuleDamaged` → `EngineStorage.OnModuleDamaged`),
//! a nested type's `.` for `+` (`BaseAIBrain.BasicAIState.X` → `BaseAIBrain+BasicAIState.X`) and an
//! auto-property's accessor (`BasePlayer.get_IsBeingSpectated` → `BasePlayer.IsBeingSpectated`; a
//! `set_` one only onto a port fn named `set_…`, a `get_` one never).

use std::collections::HashMap;

/// Every tag by its `+`-free spelling; `None` where two tags share one.
pub struct Spellings(HashMap<String, Option<&'static str>>);

impl Spellings {
    pub fn new(tags: impl IntoIterator<Item = &'static str>) -> Self {
        let mut m: HashMap<String, Option<&'static str>> = HashMap::new();
        for t in tags {
            m.entry(t.replace('+', ".")).and_modify(|o| *o = o.filter(|o| *o == t)).or_insert(Some(t));
        }
        Self(m)
    }

    /// The tag `f` runs under; `setter(tag)`: whether that tag's port fn is a `set_…` one.
    pub fn resolve(&self, f: &str, setter: impl Fn(&str) -> bool) -> Option<&'static str> {
        let canon = f.replace('+', ".");
        let (head, m) = canon.rsplit_once('.')?;
        let accessor = m.strip_prefix("get_").map(|p| (p, false)).or_else(|| m.strip_prefix("set_").map(|p| (p, true)));
        let names = std::iter::once((canon.clone(), None)).chain(accessor.map(|(p, set)| (format!("{head}.{p}"), Some(set))));
        for (name, set) in names {
            let mut s = name.as_str();
            loop {
                if let Some(Some(tag)) = self.0.get(s)
                    && set.is_none_or(|set| setter(tag) == set)
                {
                    return Some(tag);
                }
                match s.split_once('.') {
                    Some((_, rest)) if rest.contains('.') => s = rest,
                    _ => break,
                }
            }
        }
        None
    }
}

