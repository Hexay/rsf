//! `ItemDefinition` methods over [`GDef`].

use super::GDef;

/// `Rust.Era`.
pub mod era {
    pub const NONE: i32 = 0;
    pub const ANY: i32 = 1;
}

impl GDef {
    /// port: ItemDefinition.MatchesItemId — `redirect_of` is `isRedirectOf.itemid`.
    #[crate::probe::hit]
    pub fn matches_item_id(&self, itemid: i32, redirect_allowed: bool) -> bool {
        if self.itemid == itemid {
            return true;
        }
        redirect_allowed && self.redirect_of == Some(itemid)
    }

    /// port: ItemDefinition.GetWorldModel(Int32)
    #[crate::probe::hit]
    pub fn world_model_for(&self, amount: i32) -> u32 {
        self.world_models.iter().rev().find(|(min, _)| amount >= *min).map_or(self.world_model, |(_, p)| *p)
    }

    /// port: ItemDefinition.GetWorldModelMass — the cache aside: a valid prefab's nonzero mass, else 1.
    #[crate::probe::hit]
    pub fn world_model_mass(&self) -> f32 {
        if self.world_model != 0 && self.world_model_mass != 0.0 {
            return self.world_model_mass;
        }
        1.0
    }

    /// port: ItemDefinition.SupportsItemOwnership — `stackable_ownership` = `Inventory.stackable_item_ownership`.
    #[crate::probe::hit]
    pub fn supports_item_ownership(&self, stackable_ownership: bool) -> bool {
        if self.stackable != 1 {
            return self.supports_stackable_ownership && stackable_ownership;
        }
        true
    }

    /// port: ItemDefinition.get_isWearable
    #[crate::probe::hit]
    pub fn is_wearable(&self) -> bool {
        self.wearable
    }

    /// port: ItemDefinition.get_Blueprint — whether the component exists (the cache is not state).
    #[crate::probe::hit]
    pub fn blueprint(&self) -> bool {
        self.has_blueprint
    }

    /// port: ItemDefinition.IsAllowed(EraRestriction) — `game_mode_allows` = the active game mode's
    /// `IsAllowed(this, restriction)` (true with no game mode); `server_era` = `ConVar.Server.Era`;
    /// `redirect` = `isRedirectOf`.
    #[crate::probe::hit]
    pub fn is_allowed(&self, restriction: i32, game_mode_allows: bool, server_era: i32, redirect: Option<&GDef>) -> bool {
        if !game_mode_allows {
            return false;
        }
        self.is_allowed_in_era(restriction, server_era, redirect)
    }

    /// port: ItemDefinition.IsAllowedInEra(EraRestriction)
    #[crate::probe::hit]
    pub fn is_allowed_in_era(&self, restriction: i32, server_era: i32, redirect: Option<&GDef>) -> bool {
        if server_era == era::NONE {
            return true;
        }
        self.is_allowed_in_era_at(restriction, server_era, redirect)
    }

    /// port: ItemDefinition.IsAllowedInEra(EraRestriction,Era) — a redirect asks its target with
    /// the server era (the one-argument overload). TODO(exact): the target's own `isRedirectOf`.
    #[crate::probe::hit]
    pub fn is_allowed_in_era_at(&self, restriction: i32, server_era: i32, redirect: Option<&GDef>) -> bool {
        if server_era == era::NONE {
            return true;
        }
        if let Some(r) = redirect {
            return r.is_allowed_in_era(restriction, server_era, None);
        }
        match self.era {
            era::NONE | era::ANY => true,
            e if e <= server_era => {
                !(restriction != 0 && self.era_restrictions != 0 && restriction & self.era_restrictions != self.era_restrictions)
            }
            _ => false,
        }
    }
}
