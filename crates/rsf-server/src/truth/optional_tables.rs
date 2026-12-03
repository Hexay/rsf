//! The optional truth files kept on `Prefabs` / `ItemDefinitions` (absent file: empty table).

use super::{Truth, clothing_movement, field_poses, livestock_species, livestock_specials, prefab_attributes, prefab_comps, scriptables};
use crate::Error;

pub(super) fn load(truth: &mut Truth, read: impl Fn(&str) -> Option<String>) -> Result<(), Error> {
    if let Some(text) = read(livestock_specials::FILE) {
        truth.prefabs.livestock_specials = livestock_specials::from_json(&text)?;
    }
    if let Some(text) = read(livestock_species::FILE) {
        truth.prefabs.livestock_species = livestock_species::from_json(&text)?;
    }
    if let Some(text) = read(prefab_comps::FILE) {
        truth.prefabs.comps = prefab_comps::PrefabCompTable::from_json(&text)?.into();
    }
    if let Some(text) = read(prefab_attributes::FILE) {
        truth.prefabs.attributes = prefab_attributes::PrefabAttributes::from_json(&text)?.into();
    }
    if let Some(text) = read(field_poses::FIELD_POSES_FILE) {
        truth.prefabs.field_poses = field_poses::FieldPoses::from_json(&text)?.into();
    }
    if let Some(text) = read(scriptables::FILE) {
        truth.prefabs.scriptables = scriptables::Scriptables::from_json(&text)?.into();
    }
    if let Some(text) = read(clothing_movement::CLOTHING_MOVEMENT_FILE) {
        truth.items.clothing_movement = clothing_movement::ClothingMovements::from_json(&text)?;
    }
    Ok(())
}
