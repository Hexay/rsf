//! `TMP_FontAsset.ReadFontAssetDefinition`: the lookups built from the serialized tables.
//!
//! Only "1.1.0" assets with font feature records: the legacy kerning table / glyph info upgrades are not ported.

use std::collections::HashMap;

use crate::font::{Character, FontAsset, FontSource, Fonts, Glyph, MarkRecord, PairRecord};
use crate::hash::{get_hash_code, get_simple_hash_code};
use crate::types::{style, weight};

const SYNTHESIZED_CHARACTERS: [u32; 12] = [3, 9, 10, 11, 13, 1564, 8203, 8206, 8207, 8232, 8233, 8288];
const DEFAULT_MATERIAL_SUFFIX: &str = " Atlas Material";

impl Fonts {
    /// Every font of `sources` read as the original reads it on first use; cross references are indices into `sources`.
    pub fn new(sources: Vec<FontSource>) -> Fonts {
        let assets = sources.into_iter().enumerate().map(|(index, source)| FontAsset::read(index, source)).collect();
        Fonts { assets }
    }
}

impl FontAsset {
    /// port: TMP_FontAsset.ReadFontAssetDefinition
    pub fn read(index: usize, source: FontSource) -> FontAsset {
        let glyph_lookup = glyph_lookup(&source);
        let mut character_lookup = character_lookup(index, &source, &glyph_lookup);
        let pair_lookup = pair_lookup(&source.pairs);
        let mark_to_base_lookup = mark_lookup(&source.mark_to_base);
        let mark_to_mark_lookup = mark_lookup(&source.mark_to_mark);
        add_synthesized_characters(index, &mut character_lookup);

        let mut face = source.face;
        if face.cap_line == 0.0
            && let Some(c) = character_lookup.get(&88)
        {
            face.cap_line = glyph_lookup.get(&c.glyph_index).copied().unwrap_or_default().metrics.horizontal_bearing_y;
        }
        if face.mean_line == 0.0
            && let Some(c) = character_lookup.get(&120)
        {
            face.mean_line = glyph_lookup.get(&c.glyph_index).copied().unwrap_or_default().metrics.horizontal_bearing_y;
        }
        if face.scale == 0.0 {
            face.scale = 1.0;
        }
        if face.strikethrough_offset == 0.0 {
            face.strikethrough_offset = face.cap_line / 2.5;
        }
        let mut source = source;
        if source.atlas_padding == 0 && source.material.has_property("_GradientScale") {
            source.atlas_padding = source.material.float("_GradientScale") as i32 - 1;
        }
        let hash_code = get_hash_code(&source.name);
        let material_hash_code = get_simple_hash_code(&format!("{}{DEFAULT_MATERIAL_SUFFIX}", source.name));
        FontAsset { source, hash_code, material_hash_code, face, glyph_lookup, character_lookup, pair_lookup, mark_to_base_lookup, mark_to_mark_lookup }
    }

    /// port: TMP_FontAsset.AddCharacterToLookupCache
    pub fn add_character_to_lookup_cache(&mut self, unicode: u32, character: Character, font_style: i32, font_weight: i32, is_alternative_typeface: bool) {
        let mut key = unicode;
        if font_style != style::NORMAL ||font_weight != weight::REGULAR {
            key = styled_key(if is_alternative_typeface { 128 } else { 0 }, font_style, font_weight, unicode);
        }
        self.character_lookup.entry(key).or_insert(character);
    }
}

/// The character lookup key of a styled / weighted variant: flags, style and weight in the top byte.
pub fn styled_key(flags: i32, font_style: i32, font_weight: i32, unicode: u32) -> u32 {
    (((flags | font_style.wrapping_shl(4)) as u32 | (font_weight as u32 / 100)) << 24) | unicode
}

/// port: TMP_FontAsset.InitializeGlyphLookupDictionary
fn glyph_lookup(source: &FontSource) -> HashMap<u32, Glyph> {
    let mut lookup = HashMap::new();
    for glyph in &source.glyphs {
        lookup.entry(glyph.index).or_insert(*glyph);
    }
    lookup
}

/// port: TMP_FontAsset.InitializeCharacterLookupDictionary
fn character_lookup(font: usize, source: &FontSource, glyphs: &HashMap<u32, Glyph>) -> HashMap<u32, Character> {
    let mut lookup = HashMap::new();
    for entry in &source.characters {
        lookup.entry(entry.unicode).or_insert_with(|| Character {
            unicode: entry.unicode,
            glyph_index: entry.glyph_index,
            scale: entry.scale,
            // The original throws on a character whose glyph is not in the glyph table.
            glyph: glyphs.get(&entry.glyph_index).copied().unwrap_or_default(),
            font,
        });
    }
    lookup
}

/// port: TMP_FontAsset.InitializeGlyphPaidAdjustmentRecordsLookupDictionary
fn pair_lookup(records: &[PairRecord]) -> HashMap<u32, PairRecord> {
    let mut lookup = HashMap::new();
    for record in records {
        lookup.entry((record.second_glyph << 16) | record.first_glyph).or_insert(*record);
    }
    lookup
}

/// port: TMP_FontAsset.InitializeMarkToBaseAdjustmentRecordsLookupDictionary / InitializeMarkToMarkAdjustmentRecordsLookupDictionary
fn mark_lookup(records: &[MarkRecord]) -> HashMap<u32, MarkRecord> {
    let mut lookup = HashMap::new();
    for record in records {
        lookup.entry((record.mark_glyph << 16) | record.base_glyph).or_insert(*record);
    }
    lookup
}

/// port: TMP_FontAsset.AddSynthesizedCharactersAndFaceMetrics
///
/// A static atlas has no font face to load: every missing control character gets a zero-metric glyph.
fn add_synthesized_characters(font: usize, lookup: &mut HashMap<u32, Character>) {
    for unicode in SYNTHESIZED_CHARACTERS {
        lookup.entry(unicode).or_insert(Character { unicode, glyph_index: 0, scale: 1.0, glyph: Glyph { scale: 1.0, ..Glyph::default() }, font });
    }
}
