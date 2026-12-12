//! `TextMeshProUGUI.SetArraySizes`: the counting pass (characters, material references, mesh sizes).
//!
//! Not modelled: emoji fallback, ligature substitution, glyph variants (a variation selector is
//! still consumed), multi-atlas fallback materials, `m_VertexBufferAutoSizeReduction` (off by default).
//! A sub text object's padding lives in `material_references[i].padding`.

use std::collections::HashMap;

use crate::chars::{is_lower, is_upper, is_white_space, to_lower, to_upper};
use crate::font::Character;
use crate::font_lookup::{get_character_from_font_asset, get_character_from_font_assets};
use crate::info::{CharacterInfo, MeshInfo};
use crate::mesh::{new_mesh_info, resize_mesh_info};
use crate::padding::get_padding;
use crate::parse::next_power_of_two;
use crate::state::{MaterialReference, TextState};
use crate::types::{overflow, style, weight};

const MAX_REFERENCES: i32 = 16383;

/// port: TMP_TextInfo.Resize (block allocated)
fn block_size(size: i32) -> i32 {
    if size > 1024 { size + 256 } else { next_power_of_two(size) }
}

fn is_variation_selector(unicode: u32) -> bool {
    (65024..=65039).contains(&unicode) || (917_760..=917_999).contains(&unicode)
}

impl TextState {
    /// port: TextMeshProUGUI.SetArraySizes
    pub fn set_array_sizes(&mut self) -> i32 {
        self.total_character_count = 0;
        self.is_using_bold = false;
        self.is_text_layout_phase = false;
        self.flow.tag_no_parsing = false;
        self.flow.font_style_internal = self.font_style;
        self.flow.font_style_stack.clear();
        self.font_weight_internal = if (self.flow.font_style_internal & style::BOLD) == style::BOLD { weight::BOLD } else { self.font_weight };
        self.flow.font_weight_stack.set_default(self.font_weight_internal);
        self.flow.current_font_asset = self.font_asset;
        let mut current_material = self.font_asset as i32;
        self.flow.current_material_index = 0;
        let mut material_index_pairs: HashMap<i32, i32> = HashMap::new();
        let reference = MaterialReference { index: 0, font: self.font_asset, has_font: true, padding: self.padding, ..MaterialReference::default() };
        self.flow.material_reference_stack.set_default(reference);
        self.material_reference_index_lookup.clear();
        self.add_material_reference(current_material, self.font_asset);
        if (self.text_info.character_info.len() as i32) < self.internal_text_processing_array_size {
            self.text_info.character_info.resize(self.internal_text_processing_array_size as usize, CharacterInfo::default());
        }
        self.text_element_type = 0;
        if self.overflow_mode == overflow::ELLIPSIS {
            self.count_ellipsis(current_material);
        }

        let mut i = 0usize;
        while i < self.text_processing_array.len() && self.text_processing_array[i].unicode != 0 {
            if self.total_character_count as usize >= self.text_info.character_info.len() {
                self.text_info.character_info.resize(block_size(self.total_character_count + 1) as usize, CharacterInfo::default());
            }
            let mut unicode = self.text_processing_array[i].unicode;
            if self.is_rich_text && unicode == 60 {
                let mut end_index = 0;
                if self.validate_html_tag(i as i32 + 1, &mut end_index) {
                    i = end_index as usize + 1;
                    if (self.flow.font_style_internal & style::BOLD) == style::BOLD {
                        self.is_using_bold = true;
                    }
                    continue;
                }
            }
            let mut is_fallback = false;
            let previous_font = self.flow.current_font_asset;
            let previous_material = current_material;
            let previous_material_index = self.flow.current_material_index;
            if self.text_element_type == 0 {
                unicode = self.cased(unicode);
            }
            let next = self.text_processing_array.get(i + 1).map_or(0, |e| e.unicode);
            let (element, is_alternative_typeface) = self.resolve_element(&mut unicode, i);
            if element.font != self.flow.current_font_asset {
                is_fallback = true;
                self.flow.current_font_asset = element.font;
            }
            if is_variation_selector(next) {
                self.text_processing_array[i + 1].unicode = 26;
                i += 1;
            }
            let font = self.flow.current_font_asset;
            let source = self.text_processing_array[i];
            let info = &mut self.text_info.character_info[self.total_character_count as usize];
            info.element_type = 0;
            info.text_element = Some(element);
            info.is_using_alternate_typeface = is_alternative_typeface;
            info.character = unicode as u16;
            info.index = source.string_index;
            info.string_length = source.length;
            info.font = font;
            if is_fallback && font != self.font_asset {
                current_material = if self.settings.match_material_preset { self.get_fallback_material(current_material, font) } else { font as i32 };
                self.flow.current_material_index = self.add_material_reference(current_material, font);
            }
            if !is_white_space(unicode as u16) && unicode != 8203 {
                let index = self.flow.current_material_index;
                if self.material_references[index as usize].reference_count >= MAX_REFERENCES {
                    let paired = material_index_pairs.get(&index).copied().filter(|&p| is_fallback && self.material_references[p as usize].reference_count < MAX_REFERENCES);
                    self.flow.current_material_index = match paired {
                        Some(paired) => paired,
                        None => {
                            let copy = self.copy_material(current_material, font);
                            let added = self.add_material_reference(copy, font);
                            if is_fallback {
                                material_index_pairs.insert(index, added);
                            }
                            added
                        }
                    };
                }
                self.material_references[self.flow.current_material_index as usize].reference_count += 1;
            }
            let index = self.flow.current_material_index;
            self.text_info.character_info[self.total_character_count as usize].material_reference_index = index;
            self.material_references[index as usize].is_fallback_material = is_fallback;
            if is_fallback {
                self.flow.current_font_asset = previous_font;
                current_material = previous_material;
                self.flow.current_material_index = previous_material_index;
            }
            self.total_character_count += 1;
            i += 1;
        }

        if self.is_calculating_preferred_values {
            self.is_calculating_preferred_values = false;
            return self.total_character_count;
        }
        self.size_meshes();
        self.total_character_count
    }

    /// The ellipsis character's material reference, or the switch to truncation when no font has one.
    fn count_ellipsis(&mut self, current_material: i32) {
        self.get_ellipsis_special_character(self.flow.current_font_asset);
        if self.ellipsis.character.is_none() {
            self.overflow_mode = overflow::TRUNCATE;
            return;
        }
        let font = self.ellipsis.font;
        if font != self.flow.current_font_asset {
            let material = if self.settings.match_material_preset && current_material != font as i32 { self.get_fallback_material(current_material, font) } else { font as i32 };
            self.ellipsis.material_index = self.add_material_reference(material, font);
            self.material_references[self.ellipsis.material_index as usize].reference_count = 0;
        }
    }

    /// The upper / lower / small caps font styles applied to one UTF-16 unit.
    fn cased(&self, unicode: u32) -> u32 {
        let unit = unicode as u16;
        let font_style = self.flow.font_style_internal;
        if (font_style & style::UPPER_CASE) == style::UPPER_CASE {
            if is_lower(unit) {
                return to_upper(unit) as u32;
            }
        } else if (font_style & style::LOWER_CASE) == style::LOWER_CASE {
            if is_upper(unit) {
                return to_lower(unit) as u32;
            }
        } else if (font_style & style::SMALL_CAPS) == style::SMALL_CAPS && is_lower(unit) {
            return to_upper(unit) as u32;
        }
        unicode
    }

    /// The text element of `unicode`, or of the missing-glyph substitute, which also replaces the
    /// code point in the processing array.
    fn resolve_element(&mut self, unicode: &mut u32, i: usize) -> (Character, bool) {
        let font = self.flow.current_font_asset;
        let (mut element, mut is_alternative_typeface) = self.get_text_element(*unicode, font, self.flow.font_style_internal, self.font_weight_internal);
        if element.is_none() {
            let (normal, regular) = (style::NORMAL, weight::REGULAR);
            *unicode = if self.settings.missing_glyph_character == 0 { 9633 } else { self.settings.missing_glyph_character };
            self.text_processing_array[i].unicode = *unicode;
            (element, is_alternative_typeface) = get_character_from_font_asset(&self.fonts, *unicode, font, true, normal, regular);
            if element.is_none() && !self.settings.fallback_font_assets.is_empty() {
                (element, is_alternative_typeface) = get_character_from_font_assets(&self.fonts, *unicode, &self.settings.fallback_font_assets, true, normal, regular);
            }
            if element.is_none()
                && let Some(default_font) = self.settings.default_font_asset
            {
                (element, is_alternative_typeface) = get_character_from_font_asset(&self.fonts, *unicode, default_font, true, normal, regular);
            }
            for substitute in [32, 3] {
                if element.is_none() {
                    *unicode = substitute;
                    self.text_processing_array[i].unicode = substitute;
                    (element, is_alternative_typeface) = get_character_from_font_asset(&self.fonts, substitute, font, true, normal, regular);
                }
            }
        }
        // U+0003 is synthesized into every font, so the search cannot come back empty.
        (element.unwrap_or_default(), is_alternative_typeface)
    }

    /// The tail of `SetArraySizes`: one mesh per material reference, sized for its reference count.
    fn size_meshes(&mut self) {
        let count = self.material_reference_index_lookup.len();
        self.text_info.material_count = count as i32;
        if count > self.text_info.mesh_info.len() {
            self.text_info.mesh_info.resize(count, MeshInfo::default());
        }
        for l in 0..count {
            if l > 0 {
                let (extra, bold) = (self.enable_extra_padding, self.is_using_bold);
                let key = self.material_reference_index_lookup[l];
                let padding = get_padding(self.material_mut(key), extra, bold);
                self.material_references[l].padding = padding;
            }
            let reference_count = self.material_references[l].reference_count;
            let mesh = &mut self.text_info.mesh_info[l];
            if mesh.vertices.is_empty() {
                *mesh = new_mesh_info(reference_count + 1);
            } else if (mesh.vertices.len() as i32) < reference_count * 4 {
                resize_mesh_info(mesh, if reference_count > 1024 { reference_count + 256 } else { next_power_of_two(reference_count + 1) });
            }
        }
    }
}
