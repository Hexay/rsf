//! `ItemModAssociatedEntity<T>` subclasses: an entity that lives with the item (a phone's
//! `mobileinventory.entity`, a cassette's recording, a photo), not a held entity.

use super::Prefabs;

/// The mod's `entityPrefab` and its overridden properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssociatedDef {
    pub prefab: u32,
    /// `ShouldAutoCreateEntity`: created in `OnItemCreated`.
    pub auto_create: bool,
    /// `AllowNullParenting`: unparented when nothing else can hold it.
    pub allow_null_parenting: bool,
    /// `AllowHeldEntityParenting`: parented to the parent item's held entity as a last resort.
    pub allow_held_entity_parenting: bool,
    /// An `ItemModSign`: an item with an entity doesn't stack.
    pub sign: bool,
    /// An `ItemModCassette`.
    pub cassette: bool,
    /// `OwnedByParentPlayer`: `UpdateParent` makes the parent player its `OwnerID`.
    pub owned_by_parent: bool,
}

/// `(type, auto create, null parenting, held-entity parenting)` per subclass (the overrides).
const KINDS: &[(&str, bool, bool, bool)] = &[
    ("ItemModAssociatedEntityMobile", true, true, false),
    ("ItemModCassette", true, true, true),
    ("ItemModHead", true, true, false),
    ("ItemModPhoto", true, true, false),
    ("ItemModPaintable", true, true, false),
    ("ItemModSculpture", false, true, false),
    ("ItemModSign", false, true, false),
    ("ItemModRFListener", true, false, false),
    ("ItemModPager", true, false, false),
];

pub fn parse(
    components: &[serde_json::Map<String, serde_json::Value>],
    prefabs: &Prefabs,
) -> Option<AssociatedDef> {
    components.iter().find_map(|c| {
        let ty = c.get("$type")?.as_str()?;
        let &(_, auto_create, allow_null_parenting, allow_held_entity_parenting) =
            KINDS.iter().find(|k| k.0 == ty)?;
        let path = c.get("entityPrefab")?.as_str().filter(|p| !p.is_empty())?;
        Some(AssociatedDef {
            prefab: prefabs.id_of(path)?,
            auto_create,
            allow_null_parenting,
            allow_held_entity_parenting,
            sign: ty == "ItemModSign",
            cassette: ty == "ItemModCassette",
            owned_by_parent: ty == "ItemModPaintable",
        })
    })
}
