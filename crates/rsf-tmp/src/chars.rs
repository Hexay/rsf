//! .NET `char` classification and case mapping over UTF-16 units, from the oracle runtime's own
//! tables (`tmporacle chars` -> data/chars.bin; layout in tools/uioracle/tmp/TmpChars.cs).

use std::sync::OnceLock;

static DATA: &[u8] = include_bytes!("../data/chars.bin");

struct Tables {
    category: Vec<u8>,
    upper: Vec<u16>,
    lower: Vec<u16>,
}

fn u16_at(at: usize) -> u16 {
    u16::from_le_bytes([DATA[at], DATA[at + 1]])
}

fn case_map(at: &mut usize) -> Vec<u16> {
    let mut map: Vec<u16> = (0..=u16::MAX).collect();
    let n = u16_at(*at) as usize;
    *at += 2;
    for _ in 0..n {
        map[u16_at(*at) as usize] = u16_at(*at + 2);
        *at += 4;
    }
    map
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let runs = u16_at(0) as usize;
        let mut category = vec![0u8; 0x1_0000];
        for r in 0..runs {
            let first = u16_at(2 + r * 3) as usize;
            let end = if r + 1 < runs { u16_at(2 + (r + 1) * 3) as usize } else { 0x1_0000 };
            category[first..end].fill(DATA[2 + r * 3 + 2]);
        }
        let mut at = 2 + runs * 3;
        let upper = case_map(&mut at);
        let lower = case_map(&mut at);
        Tables { category, upper, lower }
    })
}

/// `UnicodeCategory` values.
pub mod category {
    pub const UPPERCASE_LETTER: u8 = 0;
    pub const LOWERCASE_LETTER: u8 = 1;
    pub const OTHER_LETTER: u8 = 4;
    pub const DECIMAL_DIGIT_NUMBER: u8 = 8;
    pub const SPACE_SEPARATOR: u8 = 11;
    pub const PARAGRAPH_SEPARATOR: u8 = 13;
    pub const CONTROL: u8 = 14;
    pub const CONNECTOR_PUNCTUATION: u8 = 18;
    pub const OTHER_PUNCTUATION: u8 = 24;
}

/// `char.GetUnicodeCategory`
pub fn get_unicode_category(c: u16) -> u8 {
    tables().category[c as usize]
}

/// `char.IsLetter`
pub fn is_letter(c: u16) -> bool {
    get_unicode_category(c) <= category::OTHER_LETTER
}

/// `char.IsDigit`
pub fn is_digit(c: u16) -> bool {
    get_unicode_category(c) == category::DECIMAL_DIGIT_NUMBER
}

/// `char.IsLetterOrDigit`
pub fn is_letter_or_digit(c: u16) -> bool {
    is_letter(c) || is_digit(c)
}

/// `char.IsUpper`
pub fn is_upper(c: u16) -> bool {
    get_unicode_category(c) == category::UPPERCASE_LETTER
}

/// `char.IsLower`
pub fn is_lower(c: u16) -> bool {
    get_unicode_category(c) == category::LOWERCASE_LETTER
}

/// `char.IsPunctuation`
pub fn is_punctuation(c: u16) -> bool {
    (category::CONNECTOR_PUNCTUATION..=category::OTHER_PUNCTUATION).contains(&get_unicode_category(c))
}

/// `char.IsSeparator`
pub fn is_separator(c: u16) -> bool {
    (category::SPACE_SEPARATOR..=category::PARAGRAPH_SEPARATOR).contains(&get_unicode_category(c))
}

/// `char.IsControl`
pub fn is_control(c: u16) -> bool {
    get_unicode_category(c) == category::CONTROL
}

/// `char.IsWhiteSpace`: separators plus the Latin-1 controls .NET lists.
pub fn is_white_space(c: u16) -> bool {
    is_separator(c) || matches!(c, 0x09..=0x0d | 0x85)
}

/// `char.ToUpper`
pub fn to_upper(c: u16) -> u16 {
    tables().upper[c as usize]
}

/// `char.ToLower`
pub fn to_lower(c: u16) -> u16 {
    tables().lower[c as usize]
}

/// `char.IsHighSurrogate`
pub fn is_high_surrogate(c: u16) -> bool {
    (0xd800..=0xdbff).contains(&c)
}

/// `char.IsLowSurrogate`
pub fn is_low_surrogate(c: u16) -> bool {
    (0xdc00..=0xdfff).contains(&c)
}

/// `char.ConvertToUtf32(char, char)`
pub fn convert_to_utf32(high: u16, low: u16) -> u32 {
    (((high as u32) - 0xd800) << 10) + ((low as u32) - 0xdc00) + 0x1_0000
}
