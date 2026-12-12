//! Text string -> backing array -> processing array.

use crate::chars::convert_to_utf32;
use crate::state::{TextElement, TextState};
use crate::tags_util::{hash_step, hex_to_int, tag, to_upper_fast};

/// port: Mathf.NextPowerOfTwo
pub fn next_power_of_two(value: i32) -> i32 {
    let mut v = value.wrapping_sub(1);
    v |= v >> 16;
    v |= v >> 8;
    v |= v >> 4;
    v |= v >> 2;
    v |= v >> 1;
    v.wrapping_add(1)
}

fn is_hex(c: u32) -> bool {
    matches!(c, 48..=57 | 97..=102 | 65..=70)
}

/// port: TMP_Text.IsValidUTF16 / TMP_Text.IsValidUTF32 (`digits` 4 / 8)
fn is_valid_utf(text: &[u32], index: usize, digits: usize) -> bool {
    text[index..index + digits].iter().all(|&c| is_hex(c))
}

/// port: TMP_Text.GetUTF16 / TMP_Text.GetUTF32 (`digits` 4 / 8)
fn get_utf(text: &[u32], index: usize, digits: usize) -> u32 {
    let mut value: u32 = 0;
    for d in 0..digits {
        value = value.wrapping_add(hex_to_int(text[index + d] as u16) << (4 * (digits - 1 - d)));
    }
    value
}

/// port: TMP_Text.GetMarkupTagHashCode(TextBackingContainer, int)
fn get_markup_tag_hash_code(text: &[u32], read_index: usize) -> i32 {
    let mut hash = 0;
    let end = read_index + 16;
    let mut at = read_index;
    while at < end && at < text.len() {
        let c = text[at];
        if c == 62 || c == 61 || c == 32 {
            return hash;
        }
        // ToUpperASCIIFast: the same lookup string as ToUpperFast
        hash = hash_step(hash, to_upper_fast(c));
        at += 1;
    }
    hash
}

impl TextState {
    /// port: TMP_Text.ParseInputText
    pub fn parse_input_text(&mut self) {
        let count = self.populate_text_backing_array();
        self.populate_text_processing_array(count);
        self.set_array_sizes();
    }

    /// port: TMP_Text.PopulateTextBackingArray(string)
    ///
    /// Returns the container's `Count`.
    fn populate_text_backing_array(&mut self) -> i32 {
        let length = self.text.len();
        if length >= self.text_backing_array.len() {
            self.text_backing_array.resize(next_power_of_two(length as i32 + 1) as usize, 0);
        }
        for (slot, &unit) in self.text_backing_array.iter_mut().zip(&self.text) {
            *slot = unit as u32;
        }
        self.text_backing_array[length] = 0;
        length as i32
    }

    /// port: TMP_Text.ResizeInternalArray (both overloads; `size` = the array's length for the first)
    fn resize_text_processing_array(&mut self, size: i32) {
        self.text_processing_array.resize(next_power_of_two(size + 1) as usize, TextElement::default());
    }

    /// The `\` escape at `i`: (unicode, length, units skipped).
    fn escape_at(&self, i: usize, count: usize) -> Option<(u32, i32, usize)> {
        let text = &self.text_backing_array;
        if !self.parse_ctrl_characters {
            return None;
        }
        match text[i + 1] {
            110 => Some((10, 1, 1)),
            114 => Some((13, 1, 1)),
            116 => Some((9, 1, 1)),
            118 => Some((11, 1, 1)),
            117 if count > i + 5 && is_valid_utf(text, i + 2, 4) => Some((get_utf(text, i + 2, 4), 6, 5)),
            85 if count > i + 9 && is_valid_utf(text, i + 2, 8) => Some((get_utf(text, i + 2, 8), 10, 9)),
            _ => None,
        }
    }

    /// The character a `<...>` at `i` stands for: (unicode, length, units skipped). Also tracks `<noparse>`.
    fn markup_character_at(&mut self, i: usize) -> Option<(u32, i32, usize)> {
        let replacement = match get_markup_tag_hash_code(&self.text_backing_array, i + 1) {
            tag::NO_PARSE => {
                self.tag_no_parsing = true;
                return None;
            }
            tag::SLASH_NO_PARSE => {
                self.tag_no_parsing = false;
                return None;
            }
            tag::BR => (10, 4, 3),
            tag::CR => (13, 4, 3),
            tag::NBSP => (160, 6, 5),
            tag::ZWSP => (8203, 6, 5),
            tag::ZWJ => (8205, 5, 4),
            tag::SHY => (173, 5, 4),
            _ => return None,
        };
        if self.tag_no_parsing { None } else { Some(replacement) }
    }

    /// port: TMP_Text.PopulateTextProcessingArray
    fn populate_text_processing_array(&mut self, count: i32) {
        if (self.text_processing_array.len() as i32) < count {
            self.resize_text_processing_array(count);
        }
        let count = count as usize;
        let mut write = 0usize;
        self.tag_no_parsing = false;
        let mut i = 0usize;
        while i < count {
            let c = self.text_backing_array[i];
            if c == 0 {
                break;
            }
            let mut found = None;
            if c == 92 && i + 1 < count {
                if self.text_backing_array[i + 1] == 92 {
                    if self.parse_ctrl_characters {
                        i += 1;
                    }
                } else {
                    found = self.escape_at(i, count);
                }
            }
            if found.is_none() {
                let next = if count > i + 1 { self.text_backing_array[i + 1] } else { 0 };
                if (55296..=56319).contains(&c) && count > i + 1 && (56320..=57343).contains(&next) {
                    found = Some((convert_to_utf32(c as u16, next as u16), 2, 1));
                } else if c == 60 && self.is_rich_text {
                    found = self.markup_character_at(i);
                }
            }
            let (unicode, length, skipped) = found.unwrap_or((c, 1, 0));
            if write == self.text_processing_array.len() {
                self.resize_text_processing_array(write as i32);
            }
            self.text_processing_array[write] = TextElement { element_type: 1, unicode, string_index: i as i32, length };
            write += 1;
            i += skipped + 1;
        }
        if write == self.text_processing_array.len() {
            self.resize_text_processing_array(write as i32);
        }
        self.text_processing_array[write].unicode = 0;
        self.internal_text_processing_array_size = write as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powers() {
        assert_eq!(next_power_of_two(0), 0);
        assert_eq!(next_power_of_two(5), 8);
        assert_eq!(next_power_of_two(8), 8);
        assert_eq!(next_power_of_two(9), 16);
    }

    #[test]
    fn markup_hash() {
        let text: Vec<u32> = "<nbsp>x".chars().map(|c| c as u32).collect();
        assert_eq!(get_markup_tag_hash_code(&text, 1), tag::NBSP);
    }
}
