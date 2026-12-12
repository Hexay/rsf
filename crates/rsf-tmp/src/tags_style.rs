//! Font-style tags: b, i, s, u, mark, sub, sup, font-weight, the case tags.

use crate::state::TextState;
use crate::tags::{Family, ORTHO, Rejected, Tag};
use crate::tags_util::*;
use crate::types::{Color32, HighlightState, Offset, style, weight};

impl TextState {
    fn begin_style(&mut self, bit: i32) {
        self.font_style_internal |= bit;
        self.font_style_stack.add(bit);
    }

    fn pop_style(&mut self, bit: i32) -> bool {
        if self.font_style_stack.remove(bit) == 0 {
            self.font_style_internal &= !bit;
            return true;
        }
        false
    }

    /// The closing pattern most style tags share; true when the style bit was cleared.
    fn end_style(&mut self, bit: i32) -> bool {
        (self.font_style & bit) != bit && self.pop_style(bit)
    }

    /// The line colour of `<s>` / `<u>`: the `color` attribute capped to the text alpha, else the text colour.
    fn line_color(&self) -> Color32 {
        let a = self.xml_attribute[1];
        if a.name_hash_code != tag::COLOR {
            return self.html_color;
        }
        let mut color = hex_chars_to_color_at(&self.html_tag, a.value_start_index, a.value_length);
        color.a = if self.html_color.a < color.a { self.html_color.a } else { color.a };
        color
    }

    fn begin_mark(&mut self) -> Result<(), Rejected> {
        self.begin_style(style::HIGHLIGHT);
        let mut color = Color32::new(255, 255, 0, 64);
        let mut padding = Offset::default();
        let mut k = 0;
        while k < self.xml_attribute.len() && self.xml_attribute[k].name_hash_code != 0 {
            let a = self.xml_attribute[k];
            match a.name_hash_code {
                tag::MARK => {
                    if a.value_type == value::COLOR {
                        let first = self.xml_attribute[0];
                        color = hex_chars_to_color_at(&self.html_tag, first.value_start_index, first.value_length);
                    }
                }
                tag::COLOR => color = hex_chars_to_color_at(&self.html_tag, a.value_start_index, a.value_length),
                tag::PADDING => {
                    if get_attribute_parameters(&self.html_tag, a.value_start_index, a.value_length, &mut self.attribute_parameter_values) != 4 {
                        return Err(Rejected);
                    }
                    let p = self.attribute_parameter_values;
                    let scale = self.font_size * 0.01 * ORTHO;
                    padding = Offset { left: p[0] * scale, right: p[1] * scale, top: p[2] * scale, bottom: p[3] * scale };
                }
                _ => {}
            }
            k += 1;
        }
        color.a = if self.html_color.a < color.a { self.html_color.a } else { color.a };
        self.highlight_state = HighlightState { color, padding };
        let state = self.highlight_state;
        self.highlight_state_stack.push(state);
        Ok(())
    }

    /// `<sub>` / `<sup>` with the face's script size and offset.
    fn begin_script(&mut self, size: f32, offset: f32, bit: i32) {
        self.font_scale_multiplier *= if size > 0.0 { size } else { 1.0 };
        let baseline = self.baseline_offset;
        self.baseline_offset_stack.push(baseline);
        let reference = self.material_references[self.current_material_index as usize];
        self.material_reference_stack.push(reference);
        let face = self.fonts.assets[self.current_font_asset].face;
        let scale = self.current_font_size / face.point_size * face.scale * ORTHO;
        self.baseline_offset += offset * scale * self.font_scale_multiplier;
        self.font_style_stack.add(bit);
        self.font_style_internal |= bit;
    }

    fn end_script(&mut self, subscript: bool, bit: i32) {
        if (self.font_style_internal & bit) != bit {
            return;
        }
        // An empty stack pops `default(MaterialReference)`: a null font.
        let has_font = self.material_reference_stack.index != 0;
        let font = self.material_reference_stack.pop().font;
        if self.font_scale_multiplier < 1.0 && has_font {
            self.baseline_offset = self.baseline_offset_stack.pop();
            let face = self.fonts.assets[font].face;
            let size = if subscript { face.subscript_size } else { face.superscript_size };
            self.font_scale_multiplier /= if size > 0.0 { size } else { 1.0 };
        }
        self.pop_style(bit);
    }

    fn begin_font_weight(&mut self) -> Result<(), Rejected> {
        let value = self.tag_value(0)?;
        let hundreds = value as i32;
        if matches!(hundreds, 100 | 200 | 300 | 400 | 500 | 600 | 700 | 800 | 900) {
            self.font_weight_internal = hundreds;
        }
        let w = self.font_weight_internal;
        self.font_weight_stack.add(w);
        Ok(())
    }

    /// The style family of `ValidateHtmlTag`'s switch.
    pub(crate) fn style_tag(&mut self, t: &Tag) -> Family {
        match t.name {
            tag::BOLD => {
                self.begin_style(style::BOLD);
                self.font_weight_internal = weight::BOLD;
            }
            tag::SLASH_BOLD => {
                if self.end_style(style::BOLD) {
                    self.font_weight_internal = self.font_weight_stack.peek();
                }
            }
            tag::ITALIC => {
                self.begin_style(style::ITALIC);
                if self.xml_attribute[1].name_hash_code == tag::ANGLE {
                    self.italic_angle = self.attribute_float(1) as i32;
                    if self.italic_angle < -180 || self.italic_angle > 180 {
                        return Err(Rejected);
                    }
                } else {
                    self.italic_angle = self.fonts.assets[self.current_font_asset].source.italic_style as i32;
                }
                let angle = self.italic_angle;
                self.italic_angle_stack.add(angle);
            }
            tag::SLASH_ITALIC => {
                if (self.font_style & style::ITALIC) != style::ITALIC {
                    self.italic_angle = self.italic_angle_stack.remove();
                    self.pop_style(style::ITALIC);
                }
            }
            tag::STRIKETHROUGH => {
                self.begin_style(style::STRIKETHROUGH);
                let color = self.line_color();
                self.strikethrough_color = color;
                self.strikethrough_color_stack.add(color);
            }
            tag::SLASH_STRIKETHROUGH => {
                self.end_style(style::STRIKETHROUGH);
                self.strikethrough_color = self.strikethrough_color_stack.remove();
            }
            tag::UNDERLINE => {
                self.begin_style(style::UNDERLINE);
                let color = self.line_color();
                self.underline_color = color;
                self.underline_color_stack.add(color);
            }
            tag::SLASH_UNDERLINE => {
                self.end_style(style::UNDERLINE);
                self.underline_color = self.underline_color_stack.remove();
            }
            tag::MARK => self.begin_mark()?,
            tag::SLASH_MARK => {
                if (self.font_style & style::HIGHLIGHT) != style::HIGHLIGHT {
                    self.highlight_state_stack.remove();
                    self.highlight_state = self.highlight_state_stack.current_item();
                    self.pop_style(style::HIGHLIGHT);
                }
            }
            tag::SUBSCRIPT => {
                let face = self.fonts.assets[self.current_font_asset].face;
                self.begin_script(face.subscript_size, face.subscript_offset, style::SUBSCRIPT);
            }
            tag::SLASH_SUBSCRIPT => self.end_script(true, style::SUBSCRIPT),
            tag::SUPERSCRIPT => {
                let face = self.fonts.assets[self.current_font_asset].face;
                self.begin_script(face.superscript_size, face.superscript_offset, style::SUPERSCRIPT);
            }
            tag::SLASH_SUPERSCRIPT => self.end_script(false, style::SUPERSCRIPT),
            tag::FONT_WEIGHT => self.begin_font_weight()?,
            tag::SLASH_FONT_WEIGHT => {
                self.font_weight_stack.remove();
                self.font_weight_internal = if self.font_style_internal == style::BOLD { weight::BOLD } else { self.font_weight_stack.peek() };
            }
            tag::LOWERCASE => self.begin_style(style::LOWER_CASE),
            tag::SLASH_LOWERCASE => {
                self.end_style(style::LOWER_CASE);
            }
            tag::UPPERCASE | tag::ALLCAPS => self.begin_style(style::UPPER_CASE),
            tag::SLASH_ALLCAPS | tag::SLASH_UPPERCASE => {
                self.end_style(style::UPPER_CASE);
            }
            tag::SMALLCAPS => self.begin_style(style::SMALL_CAPS),
            tag::SLASH_SMALLCAPS => {
                self.end_style(style::SMALL_CAPS);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
