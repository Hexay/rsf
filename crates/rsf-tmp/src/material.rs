//! Material identity for material references.
//!
//! A material key stands for a `Material` instance id: `key >= 0` is font `key`'s own material,
//! `key < 0` is `fallback_materials[-key - 1]` (a preset-matched fallback or a plain copy).

use crate::font::Material;
use crate::parse::next_power_of_two;
use crate::state::{MaterialReference, TextState};

#[derive(Clone, Debug)]
pub struct FallbackMaterial {
    /// Key of the material the preset was copied from; `None` for a plain copy, which no lookup finds again.
    pub source: Option<i32>,
    pub target_font: usize,
    pub material: Material,
}

impl TextState {
    pub fn material(&self, key: i32) -> &Material {
        if key >= 0 {
            &self.fonts.assets[key as usize].source.material
        } else {
            &self.fallback_materials[(-key - 1) as usize].material
        }
    }

    pub fn material_mut(&mut self, key: i32) -> &mut Material {
        if key >= 0 {
            &mut self.fonts.assets[key as usize].source.material
        } else {
            &mut self.fallback_materials[(-key - 1) as usize].material
        }
    }

    /// port: TMP_MaterialManager.GetFallbackMaterial(Material, Material)
    ///
    /// The source material's CRC check is dropped: nothing changes a material's preset between two calls.
    pub fn get_fallback_material(&mut self, source: i32, target_font: usize) -> i32 {
        if let Some(at) = self.fallback_materials.iter().position(|f| f.source == Some(source) && f.target_font == target_font) {
            return -(at as i32) - 1;
        }
        let target = &self.fonts.assets[target_font].source.material;
        let source_material = self.material(source);
        let material = if source_material.has_property("_GradientScale") && target.has_property("_GradientScale") {
            let mut material = source_material.clone();
            material.textures.insert("_MainTex".to_owned());
            for name in ["_GradientScale", "_TextureWidth", "_TextureHeight", "_WeightNormal", "_WeightBold"] {
                material.floats.insert(name.to_owned(), target.float(name));
            }
            material
        } else {
            target.clone()
        };
        self.push_material(Some(source), target_font, material)
    }

    /// `new Material(material)`: a copy with an identity of its own.
    pub fn copy_material(&mut self, key: i32, font: usize) -> i32 {
        let material = self.material(key).clone();
        self.push_material(None, font, material)
    }

    fn push_material(&mut self, source: Option<i32>, target_font: usize, material: Material) -> i32 {
        self.fallback_materials.push(FallbackMaterial { source, target_font, material });
        -(self.fallback_materials.len() as i32)
    }

    /// port: MaterialReference.AddMaterialReference
    pub fn add_material_reference(&mut self, material: i32, font: usize) -> i32 {
        if let Some(index) = self.material_reference_index_lookup.iter().position(|&key| key == material) {
            return index as i32;
        }
        let index = self.material_reference_index_lookup.len();
        self.material_reference_index_lookup.push(material);
        if index >= self.material_references.len() {
            self.material_references.resize(next_power_of_two(index as i32 + 1) as usize, MaterialReference::default());
        }
        let reference = &mut self.material_references[index];
        reference.index = index as i32;
        reference.font = font;
        reference.has_font = true;
        reference.reference_count = 0;
        index as i32
    }
}
