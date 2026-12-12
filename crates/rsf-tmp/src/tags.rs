//! Rich-text tags: the tag lexer and the dispatch to the tag families (tags_style / tags_layout / tags_misc).

use crate::state::{TagAttribute, TextState};
use crate::tags_util::*;

/// `m_isOrthographic ? 1f : 0.1f` with the scope's orthographic canvas.
pub(crate) const ORTHO: f32 = 1.0;

/// What the lexer leaves for the tag handlers besides `xml_attribute` / `html_tag`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tag {
    /// Characters written to `html_tag`.
    pub len: i32,
    /// The unit of the last value lexed (`tagUnitType`).
    pub unit: i32,
    pub start_index: i32,
    /// `m_xmlAttribute[0].nameHashCode`
    pub name: i32,
}

/// The original's `return false` from inside the tag switch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rejected;

/// A tag family's answer: `Ok(true)` = handled and valid, `Ok(false)` = not a tag of this family.
pub(crate) type Family = Result<bool, Rejected>;

impl TextState {
    /// `ConvertToFloat` over attribute `k`'s value.
    pub(crate) fn attribute_float(&self, k: usize) -> f32 {
        let a = self.xml_attribute[k];
        convert_to_float(&self.html_tag, a.value_start_index, a.value_length)
    }

    /// Moves to the next attribute slot; false where the original runs off `m_xmlAttribute`.
    fn next_attribute(&mut self, at: &mut usize) -> bool {
        *at += 1;
        if *at >= self.xml_attribute.len() {
            return false;
        }
        self.xml_attribute[*at] = TagAttribute::default();
        true
    }

    /// The lexer half of `ValidateHtmlTag`: fills `html_tag` and `xml_attribute`. `None` = not a tag.
    fn lex_tag(&mut self, start_index: i32, end_index: &mut i32) -> Option<Tag> {
        let mut len: usize = 0;
        let mut phase: u8 = 0;
        self.xml_attribute[0] = TagAttribute::default();
        let mut value_type = value::NONE;
        let mut unit_type = unit::PIXELS;
        let mut at: usize = 0;
        *end_index = start_index;
        let mut had_space = false;
        let mut closed = false;
        let mut i = start_index as usize;
        while i < self.text_processing_array.len() && self.text_processing_array[i].unicode != 0 {
            if len >= self.html_tag.len() {
                break;
            }
            let unicode = self.text_processing_array[i].unicode;
            if unicode == 60 {
                break;
            }
            if unicode == 62 {
                closed = true;
                *end_index = i as i32;
                self.html_tag[len] = 0;
                break;
            }
            self.html_tag[len] = unicode as u16;
            len += 1;
            let upper = to_upper_fast(unicode as u16 as u32);
            if phase == 1 {
                let a = &mut self.xml_attribute[at];
                let mut value_ended = false;
                match value_type {
                    value::NONE => {
                        unit_type = unit::PIXELS;
                        match unicode {
                            43 | 45 | 46 | 48..=57 => {
                                value_type = value::NUMERICAL;
                                a.value_start_index = len as i32 - 1;
                                a.value_length += 1;
                            }
                            35 => {
                                value_type = value::COLOR;
                                a.value_start_index = len as i32 - 1;
                                a.value_length += 1;
                            }
                            34 => {
                                value_type = value::STRING;
                                a.value_start_index = len as i32;
                            }
                            _ => {
                                value_type = value::STRING;
                                a.value_start_index = len as i32 - 1;
                                a.value_hash_code = hash_step(a.value_hash_code, upper);
                                a.value_length += 1;
                            }
                        }
                        a.value_type = value_type;
                    }
                    value::NUMERICAL => {
                        if unicode == 112 || unicode == 101 || unicode == 37 || unicode == 32 {
                            unit_type = match unicode {
                                101 => unit::FONT_UNITS,
                                37 => unit::PERCENTAGE,
                                _ => unit::PIXELS,
                            };
                            a.unit_type = unit_type;
                            value_ended = true;
                        } else {
                            a.value_length += 1;
                        }
                    }
                    value::COLOR => {
                        if unicode != 32 {
                            a.value_length += 1;
                        } else {
                            unit_type = unit::PIXELS;
                            value_ended = true;
                        }
                    }
                    value::STRING => {
                        if unicode != 34 {
                            a.value_hash_code = hash_step(a.value_hash_code, upper);
                            a.value_length += 1;
                        } else {
                            unit_type = unit::PIXELS;
                            value_ended = true;
                        }
                    }
                    _ => {}
                }
                if value_ended {
                    phase = 2;
                    value_type = value::NONE;
                    if !self.next_attribute(&mut at) {
                        return None;
                    }
                }
            }
            if phase == 0 && unicode == 61 {
                phase = 1;
            }
            if phase == 0 && unicode == 32 {
                if had_space {
                    return None;
                }
                had_space = true;
                phase = 2;
                value_type = value::NONE;
                unit_type = unit::PIXELS;
                if !self.next_attribute(&mut at) {
                    return None;
                }
            }
            if phase == 0 {
                let a = &mut self.xml_attribute[at];
                a.name_hash_code = hash_step(a.name_hash_code, upper);
            }
            if phase == 2 && unicode == 32 {
                phase = 0;
            }
            i += 1;
        }
        if at + 1 < self.xml_attribute.len() {
            self.xml_attribute[at + 1] = TagAttribute::default();
        }
        if !closed {
            return None;
        }
        Some(Tag { len: len as i32, unit: unit_type, start_index, name: self.xml_attribute[0].name_hash_code })
    }

    /// port: TMP_Text.ValidateHtmlTag
    ///
    /// `chars` of the original is always `m_TextProcessingArray`.
    pub fn validate_html_tag(&mut self, start_index: i32, end_index: &mut i32) -> bool {
        let Some(t) = self.lex_tag(start_index, end_index) else {
            return false;
        };
        if self.tag_no_parsing && t.name != tag::SLASH_NO_PARSE {
            return false;
        }
        if t.name == tag::SLASH_NO_PARSE {
            self.tag_no_parsing = false;
            return true;
        }
        if self.html_tag[0] == 0x23 && matches!(t.len, 4 | 5 | 7 | 9) {
            self.html_color = hex_chars_to_color(&self.html_tag, t.len);
            let color = self.html_color;
            self.color_stack.add(color);
            return true;
        }
        self.tag_switch(&t).unwrap_or(false)
    }

    /// The tag switch, one family at a time; an unknown tag is not valid.
    fn tag_switch(&mut self, t: &Tag) -> Family {
        Ok(self.style_tag(t)? || self.layout_tag(t)? || self.margin_tag(t)? || self.misc_tag(t)?)
    }
}
