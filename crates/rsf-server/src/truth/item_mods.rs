//! An item's `itemMods` as items.json carries them, and the component lookups `items` reads off them.

use serde_json::{Map, Value};

pub type Component = Map<String, Value>;

pub fn kind(c: &Component) -> &str {
    c.get("$type").and_then(Value::as_str).unwrap_or_default()
}

/// One `itemMods` entry: its component on the definition's GameObject, None for a mod on a child
/// GameObject. TODO(exact): items.json dumps only the definition's own components.
#[derive(Debug, Clone, PartialEq)]
pub struct ModDef {
    pub kind: String,
    pub component: Option<Component>,
}

/// `itemModOrder` with each entry's component (the next unused one of its type); without the
/// order (dumps before 2026-10-28), the `ItemMod*` components in file order.
pub fn ordered(components: &[Component], order: &[String]) -> Vec<ModDef> {
    if order.is_empty() {
        let mods = components.iter().filter(|c| kind(c).starts_with("ItemMod"));
        return mods.map(|c| ModDef { kind: kind(c).to_owned(), component: Some(c.clone()) }).collect();
    }
    let mut used = vec![false; components.len()];
    order
        .iter()
        .map(|t| {
            let at = (0..components.len()).find(|&k| !used[k] && kind(&components[k]) == t);
            if let Some(k) = at {
                used[k] = true;
            }
            ModDef { kind: t.clone(), component: at.map(|k| components[k].clone()) }
        })
        .collect()
}

pub(super) fn wear_ref(components: &[Component], key: &str) -> Option<String> {
    mod_ref(components, "ItemModWearable", key)
}

pub(super) fn mod_ref(components: &[Component], ty: &str, key: &str) -> Option<String> {
    let r = mod_value(components, ty, key)?.as_str().filter(|s| !s.is_empty())?;
    Some(super::fields::ref_name(r).to_owned())
}

pub(super) fn mod_value<'a>(components: &'a [Component], ty: &str, key: &str) -> Option<&'a Value> {
    components.iter().find(|c| kind(c) == ty)?.get(key)
}
