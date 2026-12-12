//! Layout loop, first part: which element this iteration lays out (tag, substitution, case), its
//! scale and the record fields that do not depend on its position.

use crate::chars;
use crate::layout::{CHARACTER, Control, Locals};
use crate::state::TextState;
use crate::types::style;

impl TextState {
    fn load_element_source(&mut self) {
        let c = *self.cur();
        self.text_element_type = c.element_type;
        self.flow.current_material_index = c.material_reference_index;
        self.flow.current_font_asset = c.font;
    }

    pub(crate) fn layout_element(&mut self, l: &mut Locals) -> Control {
        l.unicode = self.text_processing_array[l.i as usize].unicode;
        if l.restore_count > 5 {
            l.substitution_index = self.character_count;
            l.substitution_unicode = 3;
        }
        if l.unicode == 26 {
            return Control::Continue;
        }
        if self.is_rich_text && l.unicode == 60 {
            self.is_text_layout_phase = true;
            self.text_element_type = CHARACTER;
            let mut end_index = 0;
            if self.validate_html_tag(l.i + 1, &mut end_index) {
                l.i = end_index;
                if self.text_element_type == CHARACTER {
                    return Control::Continue;
                }
            } else {
                self.load_element_source();
            }
        } else {
            self.load_element_source();
        }
        l.is_using_alternate_typeface = self.cur().is_using_alternate_typeface;
        self.is_text_layout_phase = false;
        l.is_injected_character = false;
        if l.substitution_index == self.character_count {
            l.unicode = l.substitution_unicode;
            self.text_element_type = CHARACTER;
            l.is_injected_character = true;
            match l.unicode {
                3 => {
                    self.cur().text_element = self.fonts.assets[self.flow.current_font_asset].character_lookup.get(&3).copied();
                    self.is_text_truncated = true;
                }
                8230 => {
                    let ellipsis = self.ellipsis;
                    let c = self.cur();
                    c.text_element = ellipsis.character;
                    c.element_type = CHARACTER;
                    c.font = ellipsis.font;
                    c.material_reference_index = ellipsis.material_index;
                    // The original counts the reference on the underline's material here.
                    self.material_references[self.underline.material_index as usize].reference_count += 1;
                    self.is_text_truncated = true;
                    l.substitution_index = self.character_count + 1;
                    l.substitution_unicode = 3;
                }
                _ => {}
            }
        }
        if self.character_count < self.first_visible_character && l.unicode != 3 {
            let c = self.cur();
            c.is_visible = false;
            c.character = 0x200b;
            c.line_number = 0;
            self.character_count += 1;
            return Control::Continue;
        }
        l.small_caps_multiplier = 1.0;
        if self.text_element_type == CHARACTER {
            let unit = l.unicode as u16;
            let font_style = self.flow.font_style_internal;
            if (font_style & style::UPPER_CASE) == style::UPPER_CASE {
                if chars::is_lower(unit) {
                    l.unicode = chars::to_upper(unit) as u32;
                }
            } else if (font_style & style::LOWER_CASE) == style::LOWER_CASE {
                if chars::is_upper(unit) {
                    l.unicode = chars::to_lower(unit) as u32;
                }
            } else if (font_style & style::SMALL_CAPS) == style::SMALL_CAPS && chars::is_lower(unit) {
                l.small_caps_multiplier = 0.8;
                l.unicode = chars::to_upper(unit) as u32;
            }
        }
        self.layout_element_scale(l)
    }

    fn layout_element_scale(&mut self, l: &mut Locals) -> Control {
        l.baseline_offset = 0.0;
        l.element_ascent_line = 0.0;
        l.element_descent_line = 0.0;
        // Read before the element's own font becomes current, as the original does.
        let face = self.fonts.assets[self.flow.current_font_asset].face;
        if self.text_element_type == CHARACTER {
            let c = *self.cur();
            self.cached_text_element = c.text_element;
            let Some(element) = self.cached_text_element else {
                return Control::Continue;
            };
            self.flow.current_font_asset = c.font;
            self.flow.current_material_index = c.material_reference_index;
            let size = if !l.is_injected_character || self.text_processing_array[l.i as usize].unicode != 10 || self.character_count == self.flow.first_character_of_line {
                self.flow.current_font_size * l.small_caps_multiplier / face.point_size * face.scale * l.ortho
            } else {
                self.chr(self.character_count - 1).point_size * l.small_caps_multiplier / face.point_size * face.scale * l.ortho
            };
            if l.is_injected_character && l.unicode == 8230 {
                l.element_ascent_line = 0.0;
                l.element_descent_line = 0.0;
            } else {
                l.element_ascent_line = face.ascent_line;
                l.element_descent_line = face.descent_line;
            }
            l.element_scale = size * self.flow.font_scale_multiplier * element.scale * element.glyph.scale;
            l.baseline_offset = face.baseline * size * self.flow.font_scale_multiplier * face.scale;
            let element_scale = l.element_scale;
            let c = self.cur();
            c.element_type = CHARACTER;
            c.scale = element_scale;
            let material = self.flow.current_material_index;
            l.padding = if material == 0 { self.padding } else { self.material_references[material as usize].padding };
        }
        l.unmodified_scale = l.element_scale;
        if l.unicode == 173 || l.unicode == 3 {
            l.element_scale = 0.0;
        }
        let flow = &self.flow;
        let c = &mut self.text_info.character_info[self.character_count as usize];
        c.character = l.unicode as u16;
        c.point_size = flow.current_font_size;
        c.color = flow.html_color;
        c.underline_color = flow.underline_color;
        c.strikethrough_color = flow.strikethrough_color;
        c.highlight_state = flow.highlight_state;
        c.style = flow.font_style_internal;
        l.metrics = self.cached_text_element.map(|e| e.glyph.metrics).unwrap_or_default();
        l.is_white_space = l.unicode <= 65535 && chars::is_white_space(l.unicode as u16);
        Control::Next
    }
}
