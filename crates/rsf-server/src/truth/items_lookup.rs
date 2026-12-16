//! `ItemDefinitions` construction and the `ItemManager` lookups.

use super::{ItemDefinition, ItemDefinitions};

impl ItemDefinitions {
    /// port: ItemDefinition.MatchesItemId
    #[crate::probe::hit]
    pub fn matches_item_id(&self, def: i32, itemid: i32, redirect_allowed: bool) -> bool {
        def == itemid
            || (redirect_allowed && self.get(def).and_then(|d| d.redirect_of) == Some(itemid))
    }

    pub fn new(defs: impl IntoIterator<Item = ItemDefinition>) -> Self {
        let mut d = Self::default();
        for def in defs {
            d.by_name.insert(def.shortname.clone(), def.itemid);
            d.order.push(def.itemid);
            d.by_id.insert(def.itemid, def);
        }
        d
    }

    /// port: ItemManager.FindDefinitionByPartialName — the exact shortname, else the first in
    /// list order whose shortname contains `name` ignoring case. The culture-aware `Contains`
    /// skips ignorable format characters, so a needle of only those matches `itemList[0]`
    /// (probed: U+202E gave hat.wolf).
    #[crate::probe::hit]
    pub fn by_partial_name(&self, name: &str) -> Option<&ItemDefinition> {
        if let Some(def) = self.by_name(name) {
            return Some(def);
        }
        let lower: String = name.chars().filter(|&c| !collation_ignorable(c)).collect::<String>().to_lowercase();
        self.order
            .iter()
            .filter_map(|id| self.get(*id))
            .find(|d| d.shortname.to_lowercase().contains(&lower))
    }
}

/// Unicode format characters (`Cf`) the invariant collation ignores [inferred: only U+202E is
/// probed].
fn collation_ignorable(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

impl ItemDefinitions {

    /// port: ItemManager.FindItemDefinition(int)
    #[crate::probe::hit]
    pub fn get(&self, itemid: i32) -> Option<&ItemDefinition> {
        self.by_id.get(&itemid)
    }

    /// [`Self::get`] untraced: an `Item.info` read, not a `FindItemDefinition` call.
    pub fn def(&self, itemid: i32) -> Option<&ItemDefinition> {
        self.by_id.get(&itemid)
    }

    /// port: ItemManager.FindItemDefinition(string)
    #[crate::probe::hit]
    pub fn by_name(&self, shortname: &str) -> Option<&ItemDefinition> {
        self.by_name
            .get(shortname)
            .and_then(|id| self.by_id.get(id))
    }

    /// `ItemManager.itemList`, in order.
    pub fn iter(&self) -> impl Iterator<Item = &ItemDefinition> {
        self.order.iter().filter_map(|id| self.by_id.get(id))
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}
