//! Layout loop: glyph pair adjustments (kern) and mark placement (mark, mkmk).

use crate::font::ValueRecord;
use crate::layout::{CHARACTER, Control, Locals};
use crate::preferred_util::is_base_glyph;
use crate::state::TextState;

/// `FontFeatureLookupFlags.IgnoreSpacingAdjustments`
const IGNORE_SPACING_ADJUSTMENTS: i32 = 0x100;

impl TextState {
    fn glyph_index_at(&self, at: i32) -> u32 {
        self.chr(at).text_element.map(|e| e.glyph_index).unwrap_or(0)
    }

    fn glyph_at(&self, at: i32) -> u32 {
        self.chr(at).text_element.map(|e| e.glyph.index).unwrap_or(0)
    }

    pub(crate) fn layout_adjustments(&mut self, l: &mut Locals) -> Control {
        let count = self.character_count;
        let font = &self.fonts.assets[self.flow.current_font_asset];
        let cached = self.cached_text_element.unwrap_or_default();
        l.adjustment = ValueRecord::default();
        l.character_spacing_adjustment = self.character_spacing;
        if l.kern && self.text_element_type == CHARACTER {
            let glyph_index = cached.glyph_index;
            if count < l.total_character_count - 1 && self.chr(count + 1).element_type == CHARACTER {
                let key = (self.glyph_index_at(count + 1) << 16) | glyph_index;
                if let Some(pair) = font.pair_lookup.get(&key) {
                    l.adjustment = pair.first;
                    if (pair.feature_lookup_flags & IGNORE_SPACING_ADJUSTMENTS) == IGNORE_SPACING_ADJUSTMENTS {
                        l.character_spacing_adjustment = 0.0;
                    }
                }
            }
            if count >= 1 {
                let key = (glyph_index << 16) | self.glyph_index_at(count - 1);
                let pair = if self.chr(count - 1).element_type == CHARACTER { font.pair_lookup.get(&key) } else { None };
                if let Some(pair) = pair {
                    l.adjustment = ValueRecord {
                        x_placement: l.adjustment.x_placement + pair.second.x_placement,
                        y_placement: l.adjustment.y_placement + pair.second.y_placement,
                        x_advance: l.adjustment.x_advance + pair.second.x_advance,
                        y_advance: l.adjustment.y_advance + pair.second.y_advance,
                    };
                    if (pair.feature_lookup_flags & IGNORE_SPACING_ADJUSTMENTS) == IGNORE_SPACING_ADJUSTMENTS {
                        l.character_spacing_adjustment = 0.0;
                    }
                }
            }
        }
        let x_advance_adjustment = l.adjustment.x_advance;
        l.is_base_glyph = is_base_glyph(l.unicode);
        let last_base = if l.is_base_glyph { count } else { self.flow.last_base_glyph_index };
        let scale = l.element_scale;
        let x_advance = self.flow.x_advance;
        if count > 0 && !l.is_base_glyph {
            if l.mark && last_base != i32::MIN && last_base == count - 1 {
                let key = (cached.glyph_index << 16) | self.glyph_at(last_base);
                if let Some(record) = font.mark_to_base_lookup.get(&key) {
                    let offset = (self.chr(last_base).origin - x_advance) / scale;
                    l.adjustment.x_placement = offset + record.anchor_x - record.adjust_x;
                    l.adjustment.y_placement = record.anchor_y - record.adjust_y;
                    l.character_spacing_adjustment = 0.0;
                }
            } else {
                let mut found = false;
                if l.mkmk {
                    let mut at = count - 1;
                    while at >= 0 && at != last_base {
                        let key = (cached.glyph_index << 16) | self.glyph_at(at);
                        if let Some(record) = font.mark_to_mark_lookup.get(&key) {
                            let x_offset = (self.chr(at).origin - x_advance) / scale;
                            let baseline = l.baseline_offset - self.flow.line_offset + self.flow.baseline_offset;
                            let y_offset = (self.chr(at).base_line - baseline) / scale;
                            l.adjustment.x_placement = x_offset + record.anchor_x - record.adjust_x;
                            l.adjustment.y_placement = y_offset + record.anchor_y - record.adjust_y;
                            l.character_spacing_adjustment = 0.0;
                            found = true;
                            break;
                        }
                        at -= 1;
                    }
                }
                if l.mark && last_base != i32::MIN && !found {
                    let key = (cached.glyph_index << 16) | self.glyph_at(last_base);
                    if let Some(record) = font.mark_to_base_lookup.get(&key) {
                        let offset = (self.chr(last_base).origin - x_advance) / scale;
                        l.adjustment.x_placement = offset + record.anchor_x - record.adjust_x;
                        l.adjustment.y_placement = record.anchor_y - record.adjust_y;
                        l.character_spacing_adjustment = 0.0;
                    }
                }
            }
        }
        self.flow.last_base_glyph_index = last_base;
        self.cur().adjusted_horizontal_advance = x_advance_adjustment;
        l.element_ascent_line += l.adjustment.y_placement;
        l.element_descent_line += l.adjustment.y_placement;
        Control::Next
    }
}
