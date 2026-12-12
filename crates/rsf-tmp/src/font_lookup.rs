//! `TMP_FontAssetUtilities` and `TMP_Text.GetTextElement`: which font and glyph a code point resolves to.
//!
//! A font's instance id is its arena index. The original drops lookup entries whose font asset was
//! destroyed and adds characters to dynamic atlases; neither exists here, so the searches only read.

use std::collections::HashSet;

use crate::font::{Character, Fonts};
use crate::font_read::styled_key;
use crate::state::{SpecialCharacter, TextState};
use crate::types::{style, weight};

type Found = (Option<Character>, bool);

/// port: TMP_FontAssetUtilities.GetCharacterFromFontAsset
///
/// Returns the character and `isAlternativeTypeface`.
pub fn get_character_from_font_asset(fonts: &Fonts, unicode: u32, font: usize, include_fallbacks: bool, font_style: i32, font_weight: i32) -> Found {
    get_character_from_font_asset_internal(fonts, unicode, font, include_fallbacks, font_style, font_weight, &mut HashSet::new())
}

/// port: TMP_FontAssetUtilities.GetCharacterFromFontAsset_Internal
fn get_character_from_font_asset_internal(fonts: &Fonts, unicode: u32, font: usize, include_fallbacks: bool, font_style: i32, font_weight: i32, searched: &mut HashSet<usize>) -> Found {
    let source = &fonts.assets[font];
    let italic = (font_style & style::ITALIC) == style::ITALIC;
    if italic || font_weight != weight::REGULAR {
        if let Some(character) = source.character_lookup.get(&styled_key(0x80, font_style, font_weight, unicode)) {
            return (Some(*character), true);
        }
        let slot = match font_weight {
            100 => 1,
            200 => 2,
            300 => 3,
            400 => 4,
            500 => 5,
            600 => 6,
            700 => 7,
            800 => 8,
            900 => 9,
            _ => 4,
        };
        let pair = source.source.weights.get(slot).copied().unwrap_or((None, None));
        if let Some(typeface) = if italic { pair.1 } else { pair.0 }
            && let Some(character) = fonts.assets[typeface].character_lookup.get(&unicode)
        {
            return (Some(*character), true);
        }
    } else if let Some(character) = source.character_lookup.get(&unicode) {
        return (Some(*character), false);
    }
    if include_fallbacks && !source.source.fallbacks.is_empty() {
        return search_fallbacks_for_character(fonts, unicode, font, font_style, font_weight, searched);
    }
    (None, false)
}

/// port: TMP_FontAssetUtilities.SearchFallbacksForCharacter
fn search_fallbacks_for_character(fonts: &Fonts, unicode: u32, font: usize, font_style: i32, font_weight: i32, searched: &mut HashSet<usize>) -> Found {
    for &fallback in &fonts.assets[font].source.fallbacks {
        if searched.insert(fallback) {
            let found = get_character_from_font_asset_internal(fonts, unicode, fallback, true, font_style, font_weight, searched);
            if found.0.is_some() {
                return found;
            }
        }
    }
    (None, false)
}

/// port: TMP_FontAssetUtilities.GetCharacterFromFontAssets
pub fn get_character_from_font_assets(fonts: &Fonts, unicode: u32, font_assets: &[usize], include_fallbacks: bool, font_style: i32, font_weight: i32) -> Found {
    let mut searched = HashSet::new();
    for &font in font_assets {
        let found = get_character_from_font_asset_internal(fonts, unicode, font, include_fallbacks, font_style, font_weight, &mut searched);
        if found.0.is_some() {
            return found;
        }
    }
    (None, false)
}

impl TextState {
    fn cache_text_element(&mut self, font: usize, unicode: u32, found: Found, font_style: i32, font_weight: i32) -> Option<Found> {
        let character = found.0?;
        self.fonts.assets[font].add_character_to_lookup_cache(unicode, character, font_style, font_weight, found.1);
        Some(found)
    }

    /// port: TMP_Text.GetTextElement
    pub fn get_text_element(&mut self, unicode: u32, font: usize, font_style: i32, font_weight: i32) -> Found {
        let primary = self.font_asset;
        let mut found = get_character_from_font_asset(&self.fonts, unicode, font, true, font_style, font_weight);
        if let Some(hit) = self.cache_text_element(font, unicode, found, font_style, font_weight) {
            return hit;
        }
        if font != primary {
            found = get_character_from_font_asset(&self.fonts, unicode, primary, false, font_style, font_weight);
            if let Some(hit) = self.cache_text_element(font, unicode, found, font_style, font_weight) {
                return hit;
            }
            if !self.fonts.assets[primary].source.fallbacks.is_empty() {
                found = get_character_from_font_assets(&self.fonts, unicode, &self.fonts.assets[primary].source.fallbacks, true, font_style, font_weight);
            }
            if let Some(hit) = self.cache_text_element(font, unicode, found, font_style, font_weight) {
                return hit;
            }
        }
        if font_style != style::NORMAL || font_weight != weight::REGULAR {
            found = get_character_from_font_asset(&self.fonts, unicode, font, true, style::NORMAL, weight::REGULAR);
            if let Some(hit) = self.cache_text_element(font, unicode, found, style::NORMAL, weight::REGULAR) {
                return hit;
            }
            if !self.settings.fallback_font_assets.is_empty() {
                found = get_character_from_font_assets(&self.fonts, unicode, &self.settings.fallback_font_assets, true, style::NORMAL, weight::REGULAR);
            }
            if let Some(hit) = self.cache_text_element(font, unicode, found, style::NORMAL, weight::REGULAR) {
                return hit;
            }
            if let Some(default_font) = self.settings.default_font_asset {
                found = get_character_from_font_asset(&self.fonts, unicode, default_font, true, style::NORMAL, weight::REGULAR);
            }
            if let Some(hit) = self.cache_text_element(font, unicode, found, style::NORMAL, weight::REGULAR) {
                return hit;
            }
        }
        if !self.settings.fallback_font_assets.is_empty() {
            found = get_character_from_font_assets(&self.fonts, unicode, &self.settings.fallback_font_assets, true, font_style, font_weight);
        }
        if let Some(hit) = self.cache_text_element(font, unicode, found, font_style, font_weight) {
            return hit;
        }
        if let Some(default_font) = self.settings.default_font_asset {
            found = get_character_from_font_asset(&self.fonts, unicode, default_font, true, font_style, font_weight);
        }
        if let Some(hit) = self.cache_text_element(font, unicode, found, font_style, font_weight) {
            return hit;
        }
        (None, found.1)
    }

    /// port: TMP_Text.GetSpecialCharacters
    pub fn get_special_characters(&mut self, font: usize) {
        self.get_ellipsis_special_character(font);
        self.get_underline_special_character(font);
    }

    /// port: TMP_Text.GetEllipsisSpecialCharacter
    pub fn get_ellipsis_special_character(&mut self, font: usize) {
        let (font_style, font_weight) = (self.font_style_internal, self.font_weight_internal);
        let fonts = &self.fonts;
        let mut character = get_character_from_font_asset(fonts, 8230, font, false, font_style, font_weight).0;
        if character.is_none() && !fonts.assets[font].source.fallbacks.is_empty() {
            character = get_character_from_font_assets(fonts, 8230, &fonts.assets[font].source.fallbacks, true, font_style, font_weight).0;
        }
        if character.is_none() && !self.settings.fallback_font_assets.is_empty() {
            character = get_character_from_font_assets(fonts, 8230, &self.settings.fallback_font_assets, true, font_style, font_weight).0;
        }
        if character.is_none()
            && let Some(default_font) = self.settings.default_font_asset
        {
            character = get_character_from_font_asset(fonts, 8230, default_font, true, font_style, font_weight).0;
        }
        if let Some(character) = character {
            self.ellipsis = SpecialCharacter { character: Some(character), font: character.font, material_index: 0 };
        }
    }

    /// port: TMP_Text.GetUnderlineSpecialCharacter
    pub fn get_underline_special_character(&mut self, font: usize) {
        if let Some(character) = get_character_from_font_asset(&self.fonts, 95, font, false, style::NORMAL, weight::REGULAR).0 {
            self.underline = SpecialCharacter { character: Some(character), font: character.font, material_index: 0 };
        }
    }
}
