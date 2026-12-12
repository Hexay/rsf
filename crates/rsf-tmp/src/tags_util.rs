//! Tag hashes and the value parsers `ValidateHtmlTag` reads attributes with.

use crate::types::Color32;

/// `MarkupTag` values (name / value hashes).
pub mod tag {
    pub const BOLD: i32 = 66;
    pub const SLASH_BOLD: i32 = 1613;
    pub const ITALIC: i32 = 73;
    pub const SLASH_ITALIC: i32 = 1606;
    pub const UNDERLINE: i32 = 85;
    pub const SLASH_UNDERLINE: i32 = 1626;
    pub const STRIKETHROUGH: i32 = 83;
    pub const SLASH_STRIKETHROUGH: i32 = 1628;
    pub const MARK: i32 = 2699125;
    pub const SLASH_MARK: i32 = 57644506;
    pub const SUBSCRIPT: i32 = 92132;
    pub const SLASH_SUBSCRIPT: i32 = 1770219;
    pub const SUPERSCRIPT: i32 = 92150;
    pub const SLASH_SUPERSCRIPT: i32 = 1770233;
    pub const COLOR: i32 = 81999901;
    pub const SLASH_COLOR: i32 = 1909026194;
    pub const ALPHA: i32 = 75165780;
    pub const A: i32 = 65;
    pub const SLASH_A: i32 = 1614;
    pub const SIZE: i32 = 3061285;
    pub const SLASH_SIZE: i32 = 58429962;
    pub const SPRITE: i32 = -991527447;
    pub const NO_BREAK: i32 = 2856657;
    pub const SLASH_NO_BREAK: i32 = 57477502;
    pub const FONT: i32 = 2586451;
    pub const SLASH_FONT: i32 = 57747708;
    pub const MATERIAL: i32 = 825491659;
    pub const SLASH_MATERIAL: i32 = -1100708252;
    pub const LINK: i32 = 2656128;
    pub const SLASH_LINK: i32 = 57686191;
    pub const FONT_WEIGHT: i32 = -1889896162;
    pub const SLASH_FONT_WEIGHT: i32 = -757976431;
    pub const NO_PARSE: i32 = -408011596;
    pub const SLASH_NO_PARSE: i32 = -294095813;
    pub const POSITION: i32 = 85420;
    pub const SLASH_POSITION: i32 = 1777699;
    pub const VERTICAL_OFFSET: i32 = 1952379995;
    pub const SLASH_VERTICAL_OFFSET: i32 = -11107948;
    pub const SPACE: i32 = 100083556;
    pub const PAGE: i32 = 2808691;
    pub const ALIGN: i32 = 75138797;
    pub const SLASH_ALIGN: i32 = 1916026786;
    pub const WIDTH: i32 = 105793766;
    pub const SLASH_WIDTH: i32 = 1923459625;
    pub const GRADIENT: i32 = -1999759898;
    pub const SLASH_GRADIENT: i32 = -1854491959;
    pub const CHARACTER_SPACE: i32 = -1584382009;
    pub const SLASH_CHARACTER_SPACE: i32 = -1394426712;
    pub const MONOSPACE: i32 = -1340221943;
    pub const SLASH_MONOSPACE: i32 = -1638865562;
    pub const INDENT: i32 = -1514123076;
    pub const SLASH_INDENT: i32 = -1496889389;
    pub const LINE_INDENT: i32 = -844305121;
    pub const SLASH_LINE_INDENT: i32 = 93886352;
    pub const MARGIN: i32 = -1355614050;
    pub const SLASH_MARGIN: i32 = -1649644303;
    pub const MARGIN_LEFT: i32 = -272933656;
    pub const MARGIN_RIGHT: i32 = -447416589;
    pub const LINE_HEIGHT: i32 = -799081892;
    pub const SLASH_LINE_HEIGHT: i32 = 200452819;
    pub const ACTION: i32 = -1827519330;
    pub const SLASH_ACTION: i32 = -1187217679;
    pub const SCALE: i32 = 100553336;
    pub const SLASH_SCALE: i32 = 1928413879;
    pub const ROTATE: i32 = -1000007783;
    pub const SLASH_ROTATE: i32 = -764695562;
    pub const LOWERCASE: i32 = -1506899689;
    pub const SLASH_LOWERCASE: i32 = -1451284584;
    pub const ALLCAPS: i32 = 218273952;
    pub const SLASH_ALLCAPS: i32 = -797437649;
    pub const UPPERCASE: i32 = -305409418;
    pub const SLASH_UPPERCASE: i32 = -582368199;
    pub const SMALLCAPS: i32 = -766062114;
    pub const SLASH_SMALLCAPS: i32 = 199921873;
    pub const HREF: i32 = 2535353;
    pub const ANGLE: i32 = 75347905;
    pub const PADDING: i32 = -2144568463;
    pub const DUOSPACE: i32 = 582810522;
    pub const RED: i32 = 91635;
    pub const GREEN: i32 = 87065851;
    pub const BLUE: i32 = 2457214;
    pub const YELLOW: i32 = -882444668;
    pub const ORANGE: i32 = -1108587920;
    pub const BLACK: i32 = 81074727;
    pub const WHITE: i32 = 105680263;
    pub const PURPLE: i32 = -1250222130;
    pub const GREY: i32 = 2638345;
    pub const LIGHTBLUE: i32 = 341063360;
    pub const BR: i32 = 2256;
    pub const CR: i32 = 2289;
    pub const ZWSP: i32 = 3288238;
    pub const ZWJ: i32 = 99623;
    pub const NBSP: i32 = 2869039;
    pub const SHY: i32 = 92674;
    pub const LEFT: i32 = 2660507;
    pub const RIGHT: i32 = 99937376;
    pub const CENTER: i32 = -1591113269;
    pub const JUSTIFIED: i32 = 817091359;
    pub const FLUSH: i32 = 85552164;
    pub const DEFAULT: i32 = -620974005;
}

/// `TagValueType`
pub mod value {
    pub const NONE: i32 = 0;
    pub const NUMERICAL: i32 = 1;
    pub const STRING: i32 = 2;
    pub const COLOR: i32 = 4;
}

/// `TagUnitType`
pub mod unit {
    pub const PIXELS: i32 = 0;
    pub const FONT_UNITS: i32 = 1;
    pub const PERCENTAGE: i32 = 2;
}

/// What `ConvertToFloat` returns for "no value".
pub const NO_VALUE: f32 = -32768.0;

/// port: TMP_TextUtilities.ToUpperFast
///
/// The lookup string holds '-' at the controls, at `"`, `'`, `\` and at DEL.
pub fn to_upper_fast(c: u32) -> u32 {
    match c {
        0..=31 | 34 | 39 | 92 | 127 => 45,
        97..=122 => c - 32,
        _ => c,
    }
}

/// One step of the tag hash: `((h << 5) + h) ^ upper(c)`.
pub fn hash_step(hash: i32, upper: u32) -> i32 {
    (hash.wrapping_shl(5).wrapping_add(hash)) ^ upper as i32
}

/// port: TMP_Text.HexToInt
pub fn hex_to_int(hex: u16) -> u32 {
    match hex {
        0x30..=0x39 => hex as u32 - 0x30,
        0x41..=0x46 => hex as u32 - 0x41 + 10,
        0x61..=0x66 => hex as u32 - 0x61 + 10,
        _ => 15,
    }
}

fn twice(h: &[u16], at: usize) -> u8 {
    (hex_to_int(h[at]) * 16 + hex_to_int(h[at])) as u8
}

fn pair(h: &[u16], at: usize) -> u8 {
    (hex_to_int(h[at]) * 16 + hex_to_int(h[at + 1])) as u8
}

/// port: TMP_Text.HexCharsToColor(char[], int)
pub fn hex_chars_to_color(h: &[u16], tag_count: i32) -> Color32 {
    match tag_count {
        4 => Color32::new(twice(h, 1), twice(h, 2), twice(h, 3), 255),
        5 => Color32::new(twice(h, 1), twice(h, 2), twice(h, 3), twice(h, 4)),
        7 => Color32::new(pair(h, 1), pair(h, 3), pair(h, 5), 255),
        9 => Color32::new(pair(h, 1), pair(h, 3), pair(h, 5), pair(h, 7)),
        10 => Color32::new(twice(h, 7), twice(h, 8), twice(h, 9), 255),
        11 => Color32::new(twice(h, 7), twice(h, 8), twice(h, 9), twice(h, 10)),
        13 => Color32::new(pair(h, 7), pair(h, 9), pair(h, 11), 255),
        15 => Color32::new(pair(h, 7), pair(h, 9), pair(h, 11), pair(h, 13)),
        _ => Color32::WHITE,
    }
}

/// port: TMP_Text.HexCharsToColor(char[], int, int)
pub fn hex_chars_to_color_at(h: &[u16], start_index: i32, length: i32) -> Color32 {
    let s = start_index as usize;
    match length {
        7 => Color32::new(pair(h, s + 1), pair(h, s + 3), pair(h, s + 5), 255),
        9 => Color32::new(pair(h, s + 1), pair(h, s + 3), pair(h, s + 5), pair(h, s + 7)),
        _ => Color32::WHITE,
    }
}

/// port: TMP_Text.ConvertToFloat(char[], int, int, out int)
pub fn convert_to_float_last(chars: &[u16], start_index: i32, length: i32, last_index: &mut i32) -> f32 {
    if start_index == 0 {
        *last_index = 0;
        return NO_VALUE;
    }
    let mut start_index = start_index;
    let end = start_index + length;
    let mut integer_part = true;
    let mut decimal_point: f32 = 0.0;
    let mut sign: i32 = 1;
    if chars[start_index as usize] == 0x2b {
        sign = 1;
        start_index += 1;
    } else if chars[start_index as usize] == 0x2d {
        sign = -1;
        start_index += 1;
    }
    let mut value: f32 = 0.0;
    for i in start_index..end {
        let c = chars[i as usize] as u32;
        if !(48..=57).contains(&c) {
            match c {
                46 => {}
                44 => {
                    *last_index = if i + 1 < end && chars[i as usize + 1] == 0x20 { i + 1 } else { i };
                    if value > 32767.0 {
                        return NO_VALUE;
                    }
                    return value;
                }
                _ => continue,
            }
        }
        if c == 46 {
            integer_part = false;
            decimal_point = 0.1;
        } else if integer_part {
            // uint * int is a long in C#
            value = value * 10.0 + ((c as i64 - 48) * sign as i64) as f32;
        } else {
            value += (c - 48) as f32 * decimal_point * sign as f32;
            decimal_point *= 0.1;
        }
    }
    *last_index = end;
    if value > 32767.0 {
        return NO_VALUE;
    }
    value
}

/// port: TMP_Text.ConvertToFloat(char[], int, int)
pub fn convert_to_float(chars: &[u16], start_index: i32, length: i32) -> f32 {
    let mut last_index = 0;
    convert_to_float_last(chars, start_index, length, &mut last_index)
}

/// port: TMP_Text.GetAttributeParameters
pub fn get_attribute_parameters(chars: &[u16], start_index: i32, length: i32, parameters: &mut [f32]) -> i32 {
    let (mut start_index, mut length) = (start_index, length);
    let mut last_index = start_index;
    let mut count = 0;
    while last_index < start_index + length {
        // the original throws past the array's end; no caller accepts that many values
        if count as usize >= parameters.len() {
            return count + 1;
        }
        parameters[count as usize] = convert_to_float_last(chars, start_index, length, &mut last_index);
        length -= last_index - start_index + 1;
        start_index = last_index + 1;
        count += 1;
    }
    count
}

/// `Quaternion.Euler(0, 0, degrees)` as x, y, z, w.
pub fn quaternion_euler_z(degrees: f32) -> [f32; 4] {
    let half = degrees * 0.017_453_292 * 0.5;
    [0.0, 0.0, half.sin(), half.cos()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(s: &str) -> i32 {
        s.chars().fold(0, |h, c| hash_step(h, to_upper_fast(c as u32)))
    }

    #[test]
    fn tag_hashes() {
        assert_eq!(hash("/noparse"), tag::SLASH_NO_PARSE);
        assert_eq!(hash("line-height"), tag::LINE_HEIGHT);
        assert_eq!(hash("font-weight"), tag::FONT_WEIGHT);
        assert_eq!(hash("br"), tag::BR);
    }

    #[test]
    fn floats() {
        let chars: Vec<u16> = "x=-1.5,3".encode_utf16().collect();
        let mut last = 0;
        assert_eq!(convert_to_float_last(&chars, 2, 6, &mut last), -1.5);
        assert_eq!(last, 6);
        assert_eq!(convert_to_float(&chars, 0, 3), NO_VALUE);
    }
}
