//! Layout loop: the glyph quad (bearing, padding, italic shear, rotation) and the line's running
//! ascender / descender.

use crate::layout::{CHARACTER, Control, Locals};
use crate::layout_util::{is_identity_rotation, multiply_point_3x4, rotation_matrix};
use crate::state::TextState;
use crate::types::*;

impl TextState {
    pub(crate) fn layout_quad(&mut self, l: &mut Locals) -> Control {
        let metrics = l.metrics;
        let scale = l.element_scale;
        let adj = self.char_width_adj_delta;
        let h_scale = self.character_horizontal_scale;
        if self.is_right_to_left {
            self.flow.x_advance -= metrics.horizontal_advance * (1.0 - adj) * h_scale * scale;
            if l.is_white_space || l.unicode == 8203 {
                self.flow.x_advance -= self.word_spacing * l.em_scale;
            }
        }
        l.mono_advance = 0.0;
        if self.flow.mono_spacing != 0.0 {
            l.mono_advance = if !self.duo_space || (l.unicode != 46 && l.unicode != 58 && l.unicode != 44) {
                (self.flow.mono_spacing / 2.0 - (metrics.width / 2.0 + metrics.horizontal_bearing_x) * scale) * (1.0 - adj) * h_scale
            } else {
                (self.flow.mono_spacing / 4.0 - (metrics.width / 2.0 + metrics.horizontal_bearing_x) * scale) * (1.0 - adj) * h_scale
            };
            self.flow.x_advance += l.mono_advance;
        }
        l.bold_spacing_adjustment = 0.0;
        l.style_padding = 0.0;
        let font = &self.fonts.assets[self.flow.current_font_asset];
        if self.text_element_type == CHARACTER {
            let bold = !l.is_using_alternate_typeface && (self.flow.font_style_internal & style::BOLD) == style::BOLD;
            l.bold_spacing_adjustment = if bold { font.source.bold_spacing } else { 0.0 };
            // `m_currentMaterial`: the material of the element's reference (a fallback's preset copy included).
            let material = match self.material_reference_index_lookup.get(self.flow.current_material_index as usize) {
                Some(&key) => self.material(key),
                None => &font.source.material,
            };
            if material.has_property("_GradientScale") && material.has_property("_ScaleRatioA") {
                let gradient_scale = material.float("_GradientScale");
                let scale_ratio_a = material.float("_ScaleRatioA");
                l.style_padding = (if bold { font.source.bold_style } else { font.source.normal_style }) * 0.25 * gradient_scale * scale_ratio_a;
                if l.style_padding + l.padding > gradient_scale {
                    l.padding = gradient_scale - l.style_padding;
                }
            }
        }
        let padding = l.padding;
        let style_padding = l.style_padding;
        let flow = &self.flow;
        let mut tl = V3::default();
        let mut bl = V3::default();
        let mut tr = V3::default();
        let mut br = V3::default();
        tl.x = flow.x_advance + (metrics.horizontal_bearing_x * flow.fx_scale.x - padding - style_padding + l.adjustment.x_placement) * scale * (1.0 - adj) * h_scale;
        tl.y = l.baseline_offset + (metrics.horizontal_bearing_y + padding + l.adjustment.y_placement) * scale - flow.line_offset + flow.baseline_offset;
        tl.z = 0.0;
        bl.x = tl.x;
        bl.y = tl.y - (metrics.height + padding * 2.0) * scale;
        bl.z = 0.0;
        tr.x = bl.x + (metrics.width * flow.fx_scale.x + padding * 2.0 + style_padding * 2.0) * scale * (1.0 - adj) * h_scale;
        tr.y = tl.y;
        tr.z = 0.0;
        br.x = tr.x;
        br.y = bl.y;
        br.z = 0.0;
        if self.text_element_type == CHARACTER && !l.is_using_alternate_typeface && (flow.font_style_internal & style::ITALIC) == style::ITALIC {
            let shear = flow.italic_angle as f32 * 0.01;
            let mid = (font.face.cap_line - (font.face.baseline + flow.baseline_offset)) / 2.0 * flow.font_scale_multiplier * font.face.scale;
            let top = v3(shear * ((metrics.horizontal_bearing_y + padding + style_padding - mid) * scale), 0.0, 0.0);
            let bottom = v3(shear * ((metrics.horizontal_bearing_y - metrics.height - padding - style_padding - mid) * scale), 0.0, 0.0);
            tl += top;
            bl += bottom;
            tr += top;
            br += bottom;
        }
        if !is_identity_rotation(flow.fx_rotation) {
            let m = rotation_matrix(flow.fx_rotation);
            let center = (tr + bl) / 2.0;
            tl = multiply_point_3x4(&m, tl - center) + center;
            bl = multiply_point_3x4(&m, bl - center) + center;
            tr = multiply_point_3x4(&m, tr - center) + center;
            br = multiply_point_3x4(&m, br - center) + center;
        }
        l.top_left = tl;
        l.bottom_left = bl;
        l.top_right = tr;
        l.bottom_right = br;
        let c = &mut self.text_info.character_info[self.character_count as usize];
        c.bottom_left = bl;
        c.top_left = tl;
        c.top_right = tr;
        c.bottom_right = br;
        c.origin = flow.x_advance + l.adjustment.x_placement * scale;
        c.base_line = l.baseline_offset - flow.line_offset + flow.baseline_offset + l.adjustment.y_placement * scale;
        c.aspect_ratio = (tr.x - bl.x) / (tl.y - bl.y);
        Control::Next
    }

    pub(crate) fn layout_ascender(&mut self, l: &mut Locals) -> Control {
        let scale = l.element_scale;
        let baseline_offset = self.flow.baseline_offset;
        let is_character = self.text_element_type == CHARACTER;
        l.element_ascender = if is_character { l.element_ascent_line * scale / l.small_caps_multiplier + baseline_offset } else { l.element_ascent_line * scale + baseline_offset };
        l.element_descender = if is_character { l.element_descent_line * scale / l.small_caps_multiplier + baseline_offset } else { l.element_descent_line * scale + baseline_offset };
        let mut adjusted_ascender = l.element_ascender;
        let mut adjusted_descender = l.element_descender;
        l.is_first_character_of_line = self.character_count == self.flow.first_character_of_line;
        let counts = l.is_first_character_of_line || !l.is_white_space;
        if counts {
            if baseline_offset != 0.0 {
                adjusted_ascender = max((l.element_ascender - baseline_offset) / self.flow.font_scale_multiplier, adjusted_ascender);
                adjusted_descender = min((l.element_descender - baseline_offset) / self.flow.font_scale_multiplier, adjusted_descender);
            }
            self.flow.max_line_ascender = max(adjusted_ascender, self.flow.max_line_ascender);
            self.flow.max_line_descender = min(adjusted_descender, self.flow.max_line_descender);
        }
        let line_offset = self.flow.line_offset;
        let (ascender, descender) = if counts { (l.element_ascender, l.element_descender) } else { (self.flow.max_line_ascender, self.flow.max_line_descender) };
        let (max_line_ascender, max_line_descender) = (self.flow.max_line_ascender, self.flow.max_line_descender);
        let c = self.cur();
        if counts {
            c.adjusted_ascender = adjusted_ascender;
            c.adjusted_descender = adjusted_descender;
        } else {
            c.adjusted_ascender = max_line_ascender;
            c.adjusted_descender = max_line_descender;
        }
        c.ascender = ascender - line_offset;
        c.descender = descender - line_offset;
        self.element_ascender = ascender - line_offset;
        self.flow.element_descender = descender - line_offset;
        if (self.flow.line_number == 0 || self.is_new_page) && counts {
            self.flow.max_text_ascender = self.flow.max_line_ascender;
            let cap_line = self.fonts.assets[self.flow.current_font_asset].face.cap_line;
            self.flow.max_cap_height = max(self.flow.max_cap_height, cap_line * scale / l.small_caps_multiplier);
        }
        if line_offset == 0.0 && counts {
            self.flow.page_ascender = if self.flow.page_ascender > l.element_ascender { self.flow.page_ascender } else { l.element_ascender };
        }
        Control::Next
    }
}
