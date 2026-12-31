//! The optional truth files kept on `Prefabs` / `ItemDefinitions` (absent file: empty table).

use super::{Truth, clothing_movement, color_swap, field_poses, item_loot, livestock_species, livestock_specials, prefab_attributes, prefab_comps, vines, vis_grid};
use crate::Error;

pub(super) fn load(truth: &mut Truth, read: impl Fn(&str) -> Option<String>) -> Result<(), Error> {
    if let Some(text) = read(vines::FILE) {
        truth.prefabs.vines = vines::LaunchPoints::from_json(&text)?.into();
    }
    if let Some(text) = read(livestock_specials::FILE) {
        truth.prefabs.livestock_specials = livestock_specials::from_json(&text)?;
    }
    if let Some(text) = read(livestock_species::FILE) {
        truth.prefabs.livestock_species = livestock_species::from_json(&text)?;
    }
    if let Some(text) = read(prefab_comps::FILE) {
        truth.prefabs.comps = prefab_comps::PrefabCompTable::from_json(&text)?.into();
    }
    if let Some(text) = read(color_swap::FILE) {
        truth.prefabs.color_swap = color_swap::ColorSwapLookup::from_json(&text)?.into();
    }
    if let Some(text) = read(prefab_attributes::FILE) {
        truth.prefabs.attributes = prefab_attributes::PrefabAttributes::from_json(&text)?.into();
    }
    if let Some(text) = read(field_poses::FIELD_POSES_FILE) {
        truth.prefabs.field_poses = field_poses::FieldPoses::from_json(&text)?.into();
    }
    if let Some(text) = read(clothing_movement::CLOTHING_MOVEMENT_FILE) {
        truth.items.clothing_movement = clothing_movement::ClothingMovements::from_json(&text)?;
    }
    if let Some(text) = read(item_loot::FILE) {
        truth.items.item_loot = item_loot::ItemLoots::from_json(&text)?;
    }
    if let Some(text) = read(vis_grid::FILE) {
        truth.vis_grid = vis_grid::VisGridSettings::from_json(&text)?;
    }
    Ok(())
}
