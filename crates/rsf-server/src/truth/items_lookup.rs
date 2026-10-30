//! `ItemDefinitions` construction and the `ItemManager` lookups.

use super::{ItemDefinition, ItemDefinitions};

impl ItemDefinitions {
    /// port: ItemDefinition.MatchesItemId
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
    /// list order whose shortname contains `name` ignoring case.
    pub fn by_partial_name(&self, name: &str) -> Option<&ItemDefinition> {
        if let Some(def) = self.by_name(name) {
            return Some(def);
        }
        let lower = name.to_lowercase();
        self.order
            .iter()
            .filter_map(|id| self.get(*id))
            .find(|d| d.shortname.to_lowercase().contains(&lower))
    }

    /// port: ItemManager.FindItemDefinition(int)
    pub fn get(&self, itemid: i32) -> Option<&ItemDefinition> {
        self.by_id.get(&itemid)
    }

    /// port: ItemManager.FindItemDefinition(string)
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
