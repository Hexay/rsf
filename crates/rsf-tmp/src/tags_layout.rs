//! Position and metric tags: pos, voffset, page, nobr, size, space, align, width, cspace, mspace, indent,
//! line-indent, line-height.

use crate::state::TextState;
use crate::tags::{Family, ORTHO, Rejected, Tag};
use crate::tags_util::*;
use crate::types::{LARGE_NEGATIVE_FLOAT, align, clamp, overflow};

impl TextState {
    /// The numeric value of attribute `k`; rejected where the original rejects the tag.
    pub(crate) fn tag_value(&self, k: usize) -> Result<f32, Rejected> {
        let value = self.attribute_float(k);
        if value == NO_VALUE { Err(Rejected) } else { Ok(value) }
    }

    /// Pixels and font units as most tags scale them; a percentage is rejected.
    fn px_or_em(&self, value: f32, unit_type: i32) -> Result<f32, Rejected> {
        match unit_type {
            unit::PIXELS => Ok(value * ORTHO),
            unit::FONT_UNITS => Ok(value * ORTHO * self.current_font_size),
            _ => Err(Rejected),
        }
    }

    fn size_tag(&mut self, t: &Tag) -> Result<(), Rejected> {
        let value = self.tag_value(0)?;
        if value.is_nan() || value.is_infinite() {
            return Err(Rejected);
        }
        let size = match t.unit {
            unit::PIXELS => {
                if self.html_tag[5] != 0x2b && self.html_tag[5] != 0x2d {
                    value
                } else {
                    self.font_size + value
                }
            }
            unit::FONT_UNITS => self.font_size * value,
            unit::PERCENTAGE => self.font_size * value / 100.0,
            _ => return Err(Rejected),
        };
        self.current_font_size = clamp(size, 0.0, 400.0);
        let size = self.current_font_size;
        self.size_stack.add(size);
        Ok(())
    }

    fn align_tag(&mut self) -> Result<(), Rejected> {
        self.line_justification = match self.xml_attribute[0].value_hash_code {
            tag::LEFT => align::LEFT,
            tag::RIGHT => align::RIGHT,
            tag::CENTER => align::CENTER,
            tag::JUSTIFIED => align::JUSTIFIED,
            tag::FLUSH => align::FLUSH,
            _ => return Err(Rejected),
        };
        let justification = self.line_justification;
        self.line_justification_stack.add(justification);
        Ok(())
    }

    fn monospace_tag(&mut self) -> Result<(), Rejected> {
        let value = self.tag_value(0)?;
        self.mono_spacing = self.px_or_em(value, self.xml_attribute[0].unit_type)?;
        if self.xml_attribute[1].name_hash_code == tag::DUOSPACE {
            self.duo_space = self.attribute_float(1) != 0.0;
        }
        Ok(())
    }

    fn line_height_tag(&mut self, t: &Tag) -> Result<(), Rejected> {
        let value = self.tag_value(0)?;
        match t.unit {
            unit::PIXELS => self.line_height = value * ORTHO,
            unit::FONT_UNITS => self.line_height = value * ORTHO * self.current_font_size,
            unit::PERCENTAGE => {
                let face = self.fonts.assets[self.current_font_asset].face;
                let scale = self.current_font_size / face.point_size * face.scale * ORTHO;
                self.line_height = self.fonts.assets[self.font_asset].face.line_height * value / 100.0 * scale;
            }
            _ => {}
        }
        Ok(())
    }

    /// `<indent>` and `<line-indent>` share their unit handling.
    fn indent_value(&self, value: f32, unit_type: i32, current: f32) -> f32 {
        match unit_type {
            unit::PIXELS => value * ORTHO,
            unit::FONT_UNITS => value * ORTHO * self.current_font_size,
            unit::PERCENTAGE => self.margin_width * value / 100.0,
            _ => current,
        }
    }

    /// The layout family of `ValidateHtmlTag`'s switch.
    pub(crate) fn layout_tag(&mut self, t: &Tag) -> Family {
        match t.name {
            tag::POSITION => {
                let value = self.tag_value(0)?;
                self.x_advance = match t.unit {
                    unit::PIXELS => value * ORTHO,
                    unit::FONT_UNITS => value * self.current_font_size * ORTHO,
                    unit::PERCENTAGE => self.margin_width * value / 100.0,
                    _ => return Err(Rejected),
                };
            }
            tag::SLASH_POSITION => self.is_ignoring_alignment = false,
            tag::VERTICAL_OFFSET => {
                let value = self.tag_value(0)?;
                self.baseline_offset = self.px_or_em(value, t.unit)?;
            }
            tag::SLASH_VERTICAL_OFFSET => self.baseline_offset = 0.0,
            tag::PAGE => {
                if self.overflow_mode == overflow::PAGE {
                    self.x_advance = 0.0 + self.tag_line_indent + self.tag_indent;
                    self.line_offset = 0.0;
                    self.page_number += 1;
                    self.is_new_page = true;
                }
            }
            tag::NO_BREAK => self.is_non_breaking_space = true,
            tag::SLASH_NO_BREAK => self.is_non_breaking_space = false,
            tag::SIZE => self.size_tag(t)?,
            tag::SLASH_SIZE => self.current_font_size = self.size_stack.remove(),
            tag::SPACE => {
                let value = self.tag_value(0)?;
                self.x_advance += self.px_or_em(value, t.unit)?;
            }
            tag::ALIGN => self.align_tag()?,
            tag::SLASH_ALIGN => self.line_justification = self.line_justification_stack.remove(),
            tag::WIDTH => {
                let value = self.tag_value(0)?;
                match t.unit {
                    unit::PIXELS => self.width = value * ORTHO,
                    unit::FONT_UNITS => return Err(Rejected),
                    unit::PERCENTAGE => self.width = self.margin_width * value / 100.0,
                    _ => {}
                }
            }
            tag::SLASH_WIDTH => self.width = -1.0,
            tag::CHARACTER_SPACE => {
                let value = self.tag_value(0)?;
                self.c_spacing = self.px_or_em(value, t.unit)?;
            }
            tag::SLASH_CHARACTER_SPACE => {
                if !self.is_text_layout_phase {
                    return Ok(true);
                }
                if self.character_count > 0 {
                    self.x_advance -= self.c_spacing;
                    let at = self.character_count as usize - 1;
                    self.text_info.character_info[at].x_advance = self.x_advance;
                }
                self.c_spacing = 0.0;
            }
            tag::MONOSPACE => self.monospace_tag()?,
            tag::SLASH_MONOSPACE => {
                self.mono_spacing = 0.0;
                self.duo_space = false;
            }
            tag::INDENT => {
                let value = self.tag_value(0)?;
                self.tag_indent = self.indent_value(value, t.unit, self.tag_indent);
                let indent = self.tag_indent;
                self.indent_stack.add(indent);
                self.x_advance = indent;
            }
            tag::SLASH_INDENT => self.tag_indent = self.indent_stack.remove(),
            tag::LINE_INDENT => {
                let value = self.tag_value(0)?;
                self.tag_line_indent = self.indent_value(value, t.unit, self.tag_line_indent);
                self.x_advance += self.tag_line_indent;
            }
            tag::SLASH_LINE_INDENT => self.tag_line_indent = 0.0,
            tag::LINE_HEIGHT => self.line_height_tag(t)?,
            tag::SLASH_LINE_HEIGHT => self.line_height = LARGE_NEGATIVE_FLOAT,
            _ => return Ok(false),
        }
        Ok(true)
    }
}
