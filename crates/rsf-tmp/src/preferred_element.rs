//! `CalculatePreferredValues` loop, first part: which element this is, its scale and its vertical extents.

use std::ops::ControlFlow;

use crate::chars;
use crate::preferred_calc::{Exit, Locals, Step, CHARACTER};
use crate::state::TextState;
use crate::types::*;

const NEXT: Step = ControlFlow::Break(Exit::NextElement);

impl TextState {
    /// port: TMP_Text.CalculatePreferredValues (tag / substitution / case / scale)
    pub(crate) fn preferred_resolve(&mut self, l: &mut Locals) -> Step {
        let mut c = self.text_processing_array[l.i as usize].unicode;
        if c == 26 {
            return NEXT;
        }
        if self.is_rich_text && c == 60 {
            self.is_text_layout_phase = true;
            self.text_element_type = CHARACTER;
            let mut end_index = 0;
            if self.validate_html_tag(l.i + 1, &mut end_index) {
                l.i = end_index;
                if self.text_element_type == CHARACTER {
                    return NEXT;
                }
            }
        } else {
            let info = &self.text_info.character_info[self.character_count as usize];
            self.text_element_type = info.element_type;
            self.flow.current_material_index = info.material_reference_index;
            self.flow.current_font_asset = info.font;
        }
        let cc = self.character_count as usize;
        l.is_alternate_typeface = self.text_info.character_info[cc].is_using_alternate_typeface;
        self.is_text_layout_phase = false;
        l.is_injected = false;
        if l.substitution_index == self.character_count {
            c = l.substitution_unicode;
            self.text_element_type = CHARACTER;
            l.is_injected = true;
            match c {
                3 => {
                    self.internal_character_info[cc].text_element = self.fonts.assets[self.flow.current_font_asset].character_lookup.get(&3).copied();
                    self.is_text_truncated = true;
                }
                8230 => {
                    let ellipsis = self.ellipsis;
                    let info = &mut self.internal_character_info[cc];
                    info.text_element = ellipsis.character;
                    info.element_type = CHARACTER;
                    info.font = ellipsis.font;
                    info.material_reference_index = ellipsis.material_index;
                    self.is_text_truncated = true;
                    l.substitution_index = self.character_count + 1;
                    l.substitution_unicode = 3;
                }
                _ => {}
            }
        }
        if self.character_count < self.first_visible_character && c != 3 {
            let info = &mut self.internal_character_info[cc];
            info.is_visible = false;
            info.character = 0x200b;
            info.line_number = 0;
            self.character_count += 1;
            return NEXT;
        }
        l.small_caps = 1.0;
        if self.text_element_type == CHARACTER {
            let font_style = self.flow.font_style_internal;
            if font_style & style::UPPER_CASE == style::UPPER_CASE {
                if chars::is_lower(c as u16) {
                    c = chars::to_upper(c as u16) as u32;
                }
            } else if font_style & style::LOWER_CASE == style::LOWER_CASE {
                if chars::is_upper(c as u16) {
                    c = chars::to_lower(c as u16) as u32;
                }
            } else if font_style & style::SMALL_CAPS == style::SMALL_CAPS && chars::is_lower(c as u16) {
                l.small_caps = 0.8;
                c = chars::to_upper(c as u16) as u32;
            }
        }
        l.ascender = 0.0;
        l.descender = 0.0;
        let face = self.fonts.assets[self.flow.current_font_asset].face;
        if self.text_element_type == CHARACTER {
            self.cached_text_element = self.text_info.character_info[cc].text_element;
            let Some(cached) = self.cached_text_element else {
                return NEXT;
            };
            self.flow.current_material_index = self.text_info.character_info[cc].material_reference_index;
            let scale = if !l.is_injected || self.text_processing_array[l.i as usize].unicode != 10 || self.character_count == self.flow.first_character_of_line {
                self.flow.current_font_size * l.small_caps / face.point_size * face.scale * l.ortho
            } else {
                self.text_info.character_info[cc - 1].point_size * l.small_caps / face.point_size * face.scale * l.ortho
            };
            if l.is_injected && c == 8230 {
                l.ascender = 0.0;
                l.descender = 0.0;
            } else {
                l.ascender = face.ascent_line;
                l.descender = face.descent_line;
            }
            l.element_scale = scale * self.flow.font_scale_multiplier * cached.scale * cached.glyph.scale;
            self.internal_character_info[cc].element_type = CHARACTER;
        }
        l.element_scale_unzeroed = l.element_scale;
        if c == 173 || c == 3 {
            l.element_scale = 0.0;
        }
        self.internal_character_info[cc].character = c as u16;
        l.cached = self.cached_text_element.unwrap_or_default();
        l.metrics = l.cached.glyph.metrics;
        l.is_white_space = c <= 65535 && chars::is_white_space(c as u16);
        l.c = c;
        ControlFlow::Continue(())
    }

    /// port: TMP_Text.CalculatePreferredValues (monospace offset / origin / ascender, descender)
    pub(crate) fn preferred_extents(&mut self, l: &mut Locals) {
        let cc = self.character_count as usize;
        let scale = l.element_scale;
        l.mono_advance = 0.0;
        if self.flow.mono_spacing != 0.0 {
            let m = l.cached.glyph.metrics;
            l.mono_advance = (self.flow.mono_spacing / 2.0 - (m.width / 2.0 + m.horizontal_bearing_x) * scale) * (1.0 - self.char_width_adj_delta) * self.character_horizontal_scale;
            self.flow.x_advance += l.mono_advance;
        }
        let is_character = self.text_element_type == CHARACTER;
        l.bold_spacing = 0.0;
        if is_character && !l.is_alternate_typeface && self.flow.font_style_internal & style::BOLD == style::BOLD {
            l.bold_spacing = self.fonts.assets[self.flow.current_font_asset].source.bold_spacing;
        }
        let flow = &mut self.flow;
        let info = &mut self.internal_character_info[cc];
        info.origin = flow.x_advance + l.record.x_placement * scale;
        info.base_line = 0.0 - flow.line_offset + flow.baseline_offset + l.record.y_placement * scale;
        let ascender = if is_character { l.ascender * scale / l.small_caps + flow.baseline_offset } else { l.ascender * scale + flow.baseline_offset };
        let descender = if is_character { l.descender * scale / l.small_caps + flow.baseline_offset } else { l.descender * scale + flow.baseline_offset };
        let mut adjusted_ascender = ascender;
        let mut adjusted_descender = descender;
        let counts = cc as i32 == flow.first_character_of_line || !l.is_white_space;
        if counts {
            if flow.baseline_offset != 0.0 {
                adjusted_ascender = max((ascender - flow.baseline_offset) / flow.font_scale_multiplier, adjusted_ascender);
                adjusted_descender = min((descender - flow.baseline_offset) / flow.font_scale_multiplier, adjusted_descender);
            }
            flow.max_line_ascender = max(adjusted_ascender, flow.max_line_ascender);
            flow.max_line_descender = min(adjusted_descender, flow.max_line_descender);
            info.adjusted_ascender = adjusted_ascender;
            info.adjusted_descender = adjusted_descender;
            info.ascender = ascender - flow.line_offset;
            info.descender = descender - flow.line_offset;
        } else {
            info.adjusted_ascender = flow.max_line_ascender;
            info.adjusted_descender = flow.max_line_descender;
            info.ascender = flow.max_line_ascender - flow.line_offset;
            info.descender = flow.max_line_descender - flow.line_offset;
        }
        self.element_ascender = info.ascender;
        flow.element_descender = info.descender;
        if (flow.line_number == 0 || self.is_new_page) && counts {
            flow.max_text_ascender = flow.max_line_ascender;
            let cap_line = self.fonts.assets[flow.current_font_asset].face.cap_line;
            flow.max_cap_height = max(flow.max_cap_height, cap_line * scale / l.small_caps);
        }
        l.max_visible_descender = min(l.max_visible_descender, flow.element_descender);
        if flow.line_offset == 0.0 && counts {
            flow.page_ascender = if flow.page_ascender > ascender { flow.page_ascender } else { ascender };
        }
        l.is_justified = flow.line_justification & align::FLUSH == align::FLUSH || flow.line_justification & align::JUSTIFIED == align::JUSTIFIED;
    }
}
