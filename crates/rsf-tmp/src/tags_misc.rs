//! Margin, colour, link, font / material and effect tags.

use crate::info::LinkInfo;
use crate::parse::next_power_of_two;
use crate::state::TextState;
use crate::tags::{Family, ORTHO, Rejected, Tag};
use crate::tags_util::*;
use crate::types::{Color32, v3};

/// port: TMP_LinkInfo.SetLinkID
fn set_link_id(link: &mut LinkInfo, text: &[u16], start_index: i32, length: i32) {
    let (start, length) = (start_index as usize, length as usize);
    if link.link_id.len() < length {
        link.link_id = vec![0; length];
    }
    link.link_id[..length].copy_from_slice(&text[start..start + length]);
    link.link_id_length = length as i32;
}

fn named_color(hash: i32) -> Option<Color32> {
    Some(match hash {
        tag::RED => Color32::new(255, 0, 0, 255),
        tag::LIGHTBLUE => Color32::new(173, 216, 230, 255),
        tag::BLUE => Color32::new(0, 0, 255, 255),
        tag::GREY => Color32::new(128, 128, 128, 255),
        tag::BLACK => Color32::new(0, 0, 0, 255),
        tag::GREEN => Color32::new(0, 255, 0, 255),
        tag::WHITE => Color32::WHITE,
        tag::ORANGE => Color32::new(255, 128, 0, 255),
        tag::PURPLE => Color32::new(160, 32, 240, 255),
        // Color.yellow (1, 0.92156863, 0.015686275) through the Color -> Color32 conversion
        tag::YELLOW => Color32::new(255, 235, 4, 255),
        _ => return None,
    })
}

impl TextState {
    fn margin_value(&self, value: f32, unit_type: i32, current: f32) -> f32 {
        let margin = match unit_type {
            unit::PIXELS => value * ORTHO,
            unit::FONT_UNITS => value * ORTHO * self.current_font_size,
            unit::PERCENTAGE => (self.margin_width - (if self.width != -1.0 { self.width } else { 0.0 })) * value / 100.0,
            _ => current,
        };
        if margin >= 0.0 { margin } else { 0.0 }
    }

    /// The margin family of `ValidateHtmlTag`'s switch.
    pub(crate) fn margin_tag(&mut self, t: &Tag) -> Family {
        match t.name {
            tag::MARGIN => match self.xml_attribute[0].value_type {
                value::NUMERICAL => {
                    let value = self.tag_value(0)?;
                    self.margin_left = self.margin_value(value, t.unit, self.margin_left);
                    self.margin_right = self.margin_left;
                }
                value::NONE => {
                    let mut l = 1;
                    while l < self.xml_attribute.len() && self.xml_attribute[l].name_hash_code != 0 {
                        let a = self.xml_attribute[l];
                        match a.name_hash_code {
                            tag::LEFT => {
                                let value = self.tag_value(l)?;
                                self.margin_left = self.margin_value(value, a.unit_type, self.margin_left);
                            }
                            tag::RIGHT => {
                                let value = self.tag_value(l)?;
                                self.margin_right = self.margin_value(value, a.unit_type, self.margin_right);
                            }
                            _ => {}
                        }
                        l += 1;
                    }
                }
                _ => return Err(Rejected),
            },
            tag::SLASH_MARGIN => {
                self.margin_left = 0.0;
                self.margin_right = 0.0;
            }
            tag::MARGIN_LEFT => {
                let value = self.tag_value(0)?;
                self.margin_left = self.margin_value(value, t.unit, self.margin_left);
            }
            tag::MARGIN_RIGHT => {
                let value = self.tag_value(0)?;
                self.margin_right = self.margin_value(value, t.unit, self.margin_right);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn set_html_color(&mut self, color: Color32) {
        self.html_color = color;
        self.color_stack.add(color);
    }

    fn color_tag(&mut self, t: &Tag) -> Result<(), Rejected> {
        if self.html_tag[6] == 0x23 && matches!(t.len, 10 | 11 | 13 | 15) {
            let color = hex_chars_to_color(&self.html_tag, t.len);
            self.set_html_color(color);
            return Ok(());
        }
        let color = named_color(self.xml_attribute[0].value_hash_code).ok_or(Rejected)?;
        self.set_html_color(color);
        Ok(())
    }

    /// Opens a link record for `<link>` (attribute 0) or `<a href>` (attribute 1).
    fn begin_link(&mut self, t: &Tag, attribute: usize) {
        let count = self.text_info.link_count;
        if count + 1 > self.text_info.link_info.len() as i32 {
            let size = count + 1;
            let size = if size > 1024 { size + 256 } else { next_power_of_two(size) };
            self.text_info.link_info.resize(size as usize, LinkInfo::default());
        }
        let a = self.xml_attribute[attribute];
        let link = &mut self.text_info.link_info[count as usize];
        link.link_text_first_character_index = self.character_count;
        if attribute == 0 {
            link.hash_code = a.value_hash_code;
            link.link_id_first_character_index = t.start_index + a.value_start_index;
            link.link_id_length = a.value_length;
        } else {
            link.hash_code = tag::HREF;
        }
        set_link_id(link, &self.html_tag, a.value_start_index, a.value_length);
    }

    fn end_link(&mut self) {
        let count = self.text_info.link_count;
        if count < self.text_info.link_info.len() as i32 {
            let link = &mut self.text_info.link_info[count as usize];
            link.link_text_length = self.character_count - link.link_text_first_character_index;
            self.text_info.link_count += 1;
        }
    }

    /// `<font=default>` / `<material=default>`; any other name is a failed resource lookup.
    fn default_material_tag(&mut self, with_font: bool) -> Result<(), Rejected> {
        if self.xml_attribute[0].value_hash_code != tag::DEFAULT {
            return Err(Rejected);
        }
        let reference = self.material_references[0];
        if with_font {
            self.current_font_asset = reference.font;
        }
        self.current_material_index = 0;
        self.material_reference_stack.add(reference);
        Ok(())
    }

    /// The rest of `ValidateHtmlTag`'s switch.
    pub(crate) fn misc_tag(&mut self, t: &Tag) -> Family {
        let linking = self.is_text_layout_phase && !self.is_calculating_preferred_values;
        match t.name {
            tag::FONT => self.default_material_tag(true)?,
            tag::SLASH_FONT => {
                let reference = self.material_reference_stack.remove();
                self.current_font_asset = reference.font;
                self.current_material_index = reference.index;
            }
            tag::MATERIAL => self.default_material_tag(false)?,
            tag::SLASH_MATERIAL => self.current_material_index = self.material_reference_stack.remove().index,
            tag::ALPHA => {
                if self.xml_attribute[0].value_length != 3 {
                    return Err(Rejected);
                }
                self.html_color.a = (hex_to_int(self.html_tag[7]) * 16 + hex_to_int(self.html_tag[8])) as u8;
            }
            tag::A => {
                if linking && self.xml_attribute[1].name_hash_code == tag::HREF {
                    self.begin_link(t, 1);
                }
            }
            tag::LINK => {
                if linking {
                    self.begin_link(t, 0);
                }
            }
            tag::SLASH_A | tag::SLASH_LINK => {
                if linking {
                    self.end_link();
                }
            }
            tag::COLOR => self.color_tag(t)?,
            tag::SLASH_COLOR => self.html_color = self.color_stack.remove(),
            // no gradient preset resolves
            tag::GRADIENT => return Err(Rejected),
            tag::SLASH_GRADIENT => {}
            tag::NO_PARSE => self.tag_no_parsing = true,
            tag::ACTION => {
                if self.is_text_layout_phase {
                    let id = self.xml_attribute[0].value_hash_code;
                    self.action_stack.add(id);
                }
            }
            tag::SLASH_ACTION => {
                self.action_stack.remove();
            }
            tag::SCALE => {
                let value = self.tag_value(0)?;
                self.fx_scale = v3(value, 1.0, 1.0);
            }
            tag::SLASH_SCALE => self.fx_scale = v3(1.0, 1.0, 1.0),
            tag::ROTATE => {
                let value = self.tag_value(0)?;
                self.fx_rotation = quaternion_euler_z(value);
            }
            tag::SLASH_ROTATE => self.fx_rotation = [0.0, 0.0, 0.0, 1.0],
            tag::SPRITE => {}
            _ => return Ok(false),
        }
        Ok(true)
    }
}
