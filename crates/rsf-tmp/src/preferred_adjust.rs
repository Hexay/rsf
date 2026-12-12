//! `CalculatePreferredValues` loop: pair (kern) and mark (mark, mkmk) adjustments of one glyph.

use crate::font::ValueRecord;
use crate::preferred_calc::{Locals, CHARACTER};
use crate::preferred_util::is_base_glyph;
use crate::state::TextState;

/// `FontFeatureLookupFlags.IgnoreSpacingAdjustments`
const IGNORE_SPACING_ADJUSTMENTS: i32 = 0x100;

/// port: GlyphValueRecord.op_Addition
fn add(a: ValueRecord, b: ValueRecord) -> ValueRecord {
    ValueRecord { x_placement: a.x_placement + b.x_placement, y_placement: a.y_placement + b.y_placement, x_advance: a.x_advance + b.x_advance, y_advance: a.y_advance + b.y_advance }
}

impl TextState {
    fn layout_glyph_index(&self, character: i32) -> u32 {
        self.text_info.character_info[character as usize].text_element.map(|e| e.glyph.index).unwrap_or(0)
    }

    fn preferred_mark_to_base(&self, l: &mut Locals, base: i32) {
        let key = (l.cached.glyph_index << 16) | self.layout_glyph_index(base);
        if let Some(r) = self.fonts.assets[self.flow.current_font_asset].mark_to_base_lookup.get(&key) {
            let x = (self.internal_character_info[base as usize].origin - self.flow.x_advance) / l.element_scale;
            l.record.x_placement = x + r.anchor_x - r.adjust_x;
            l.record.y_placement = r.anchor_y - r.adjust_y;
            l.spacing_adjustment = 0.0;
        }
    }

    fn preferred_mark_to_mark(&self, l: &mut Locals) -> bool {
        let font = &self.fonts.assets[self.flow.current_font_asset];
        let mut k = self.character_count - 1;
        while k >= 0 && k != self.flow.last_base_glyph_index {
            let key = (l.cached.glyph_index << 16) | self.layout_glyph_index(k);
            if let Some(r) = font.mark_to_mark_lookup.get(&key) {
                let x = (self.text_info.character_info[k as usize].origin - self.flow.x_advance) / l.element_scale;
                let baseline = 0.0 - self.flow.line_offset + self.flow.baseline_offset;
                let y = (self.internal_character_info[k as usize].base_line - baseline) / l.element_scale;
                l.record.x_placement = x + r.anchor_x - r.adjust_x;
                l.record.y_placement = y + r.anchor_y - r.adjust_y;
                l.spacing_adjustment = 0.0;
                return true;
            }
            k -= 1;
        }
        false
    }

    fn preferred_kern(&mut self, l: &mut Locals) {
        let cc = self.character_count as usize;
        let font = &self.fonts.assets[self.flow.current_font_asset];
        let glyph_index = l.cached.glyph_index;
        if self.character_count < l.total_character_count - 1 && self.text_info.character_info[cc + 1].element_type == CHARACTER {
            let next = self.text_info.character_info[cc + 1].text_element.map(|e| e.glyph_index).unwrap_or(0);
            if let Some(pair) = font.pair_lookup.get(&((next << 16) | glyph_index)) {
                l.record = pair.first;
                if pair.feature_lookup_flags & IGNORE_SPACING_ADJUSTMENTS == IGNORE_SPACING_ADJUSTMENTS {
                    l.spacing_adjustment = 0.0;
                }
            }
        }
        if self.character_count >= 1 {
            let previous = self.text_info.character_info[cc - 1];
            let key = (glyph_index << 16) | previous.text_element.map(|e| e.glyph_index).unwrap_or(0);
            if previous.element_type == CHARACTER
                && let Some(pair) = font.pair_lookup.get(&key)
            {
                l.record = add(l.record, pair.second);
                if pair.feature_lookup_flags & IGNORE_SPACING_ADJUSTMENTS == IGNORE_SPACING_ADJUSTMENTS {
                    l.spacing_adjustment = 0.0;
                }
            }
        }
        self.internal_character_info[cc].adjusted_horizontal_advance = l.record.x_advance;
    }

    /// port: TMP_Text.CalculatePreferredValues (glyph adjustments)
    pub(crate) fn preferred_adjust(&mut self, l: &mut Locals) {
        l.record = ValueRecord::default();
        l.spacing_adjustment = self.character_spacing;
        if l.kern && self.text_element_type == CHARACTER {
            self.preferred_kern(l);
        }
        l.is_base_glyph = is_base_glyph(l.c);
        if l.is_base_glyph {
            self.flow.last_base_glyph_index = self.character_count;
        }
        if self.character_count > 0 && !l.is_base_glyph {
            let base = self.flow.last_base_glyph_index;
            if l.mark && base != i32::MIN && base == self.character_count - 1 {
                self.preferred_mark_to_base(l, base);
            } else {
                let found = l.mkmk && self.preferred_mark_to_mark(l);
                if l.mark && base != i32::MIN && !found {
                    self.preferred_mark_to_base(l, base);
                }
            }
        }
        l.ascender += l.record.y_placement;
        l.descender += l.record.y_placement;
    }
}
