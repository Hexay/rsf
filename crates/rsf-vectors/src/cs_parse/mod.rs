//! Text → C# number as vanilla's Mono parses it (mscorlib `System.Number`, invariant culture):
//! `float.TryParse` (ConsoleSystem.Arg.GetFloat) and `decimal.TryParse` (Facepunch `ToFloat`,
//! `ToInt`, `ToVector3`, convar sets). `NumberToDouble` keeps only 18 digits and rounds its own way,
//! so results can differ from Rust's correctly rounded `parse` in the last bit.

mod convert;
mod integer;

pub use convert::Decimal;
pub use integer::{int32, uint64};

/// `NumberStyles` bits.
const LEADING_WHITE: u32 = 1;
const TRAILING_WHITE: u32 = 2;
const LEADING_SIGN: u32 = 4;
const TRAILING_SIGN: u32 = 8;
const DECIMAL_POINT: u32 = 0x20;
const THOUSANDS: u32 = 0x40;
const EXPONENT: u32 = 0x80;
/// `NumberStyles.Float | AllowThousands` (`float.TryParse(span, out)`).
const FLOAT: u32 = LEADING_WHITE | TRAILING_WHITE | LEADING_SIGN | DECIMAL_POINT | EXPONENT | THOUSANDS;
/// `NumberStyles.Number` (`decimal.TryParse(span, out)`).
const NUMBER: u32 = LEADING_WHITE | TRAILING_WHITE | LEADING_SIGN | TRAILING_SIGN | DECIMAL_POINT | THOUSANDS;
const MAX_DIGITS: usize = 50;

/// `Number.NumberBuffer`: the significant digits (NUL-terminated at `precision`), the decimal
/// exponent and the sign.
#[derive(Debug, Clone)]
pub struct Buffer {
    digits: [u8; MAX_DIGITS + 1],
    scale: i32,
    sign: bool,
}

impl Buffer {
    /// The digit at `i`, `0` past the terminator (the C# reads stay inside the buffer).
    fn d(&self, i: usize) -> u8 {
        self.digits.get(i).copied().unwrap_or(0)
    }
}

fn is_white(c: char) -> bool {
    c == ' ' || ('\u{9}'..='\u{d}').contains(&c)
}

/// `Number.MatchChars`: `pat` at `i`, the index after it.
fn match_chars(s: &[char], i: usize, pat: &str) -> Option<usize> {
    let mut j = i;
    for p in pat.chars() {
        let c = s.get(j).copied().unwrap_or('\0');
        if c != p && !(p == '\u{a0}' && c == ' ') {
            return None;
        }
        j += 1;
    }
    Some(j)
}

/// port: Number.ParseNumber (invariant culture, no currency or parentheses in these styles):
/// the buffer and the index it stopped at, `None` when no digits were read.
fn parse_number(s: &[char], styles: u32, parse_decimal: bool) -> Option<(Buffer, usize)> {
    let mut n = Buffer { digits: [0; MAX_DIGITS + 1], scale: 0, sign: false };
    let at = |i: usize| s.get(i).copied().unwrap_or('\0');
    let (mut state, mut i) = (0u32, 0usize);
    let mut c = at(i);
    loop {
        // invariant NumberNegativePattern is 1: no white space after the sign
        if !is_white(c) || styles & LEADING_WHITE == 0 || state & 1 != 0 {
            let sign = (styles & LEADING_SIGN != 0 && state & 1 == 0).then(|| match_chars(s, i, "+").or_else(|| match_chars(s, i, "-").inspect(|_| n.sign = true))).flatten();
            let Some(j) = sign else { break };
            state |= 1;
            i = j - 1;
        }
        i += 1;
        c = at(i);
    }
    let (mut count, mut end) = (0usize, 0usize);
    loop {
        if c.is_ascii_digit() {
            state |= 4;
            if c != '0' || state & 8 != 0 {
                if count < MAX_DIGITS {
                    n.digits[count] = c as u8;
                    count += 1;
                    if c != '0' || parse_decimal {
                        end = count;
                    }
                }
                if state & 0x10 == 0 {
                    n.scale += 1;
                }
                state |= 8;
            } else if state & 0x10 != 0 {
                n.scale -= 1;
            }
        } else if let Some(j) = (styles & DECIMAL_POINT != 0 && state & 0x10 == 0).then(|| match_chars(s, i, ".")).flatten() {
            state |= 0x10;
            i = j - 1;
        } else if let Some(j) = (styles & THOUSANDS != 0 && state & 4 != 0 && state & 0x10 == 0).then(|| match_chars(s, i, ",")).flatten() {
            i = j - 1;
        } else {
            break;
        }
        i += 1;
        c = at(i);
    }
    n.digits[end] = 0;
    if state & 4 == 0 {
        return None;
    }
    if (c == 'E' || c == 'e') && styles & EXPONENT != 0 {
        let back = i;
        i += 1;
        c = at(i);
        let mut neg = false;
        if let Some(j) = match_chars(s, i, "+") {
            i = j;
            c = at(i);
        } else if let Some(j) = match_chars(s, i, "-") {
            i = j;
            c = at(i);
            neg = true;
        }
        if c.is_ascii_digit() {
            let mut e = 0i32;
            while c.is_ascii_digit() {
                e = e * 10 + (c as i32 - 48);
                i += 1;
                c = at(i);
                if e > 1000 {
                    e = 9999;
                    while c.is_ascii_digit() {
                        i += 1;
                        c = at(i);
                    }
                }
            }
            n.scale += if neg { -e } else { e };
        } else {
            i = back;
            c = at(i);
        }
    }
    loop {
        if !is_white(c) || styles & TRAILING_WHITE == 0 {
            let sign = (styles & TRAILING_SIGN != 0 && state & 1 == 0).then(|| match_chars(s, i, "+").or_else(|| match_chars(s, i, "-").inspect(|_| n.sign = true))).flatten();
            let Some(j) = sign else { break };
            state |= 1;
            i = j - 1;
        }
        i += 1;
        c = at(i);
    }
    if state & 8 == 0 {
        if !parse_decimal {
            n.scale = 0;
        }
        if state & 0x10 == 0 {
            n.sign = false;
        }
    }
    Some((n, i))
}

/// port: Number.TryStringToNumber — the whole text parsed (trailing NULs allowed).
fn try_string_to_number(s: &str, styles: u32, parse_decimal: bool) -> Option<Buffer> {
    let s: Vec<char> = s.chars().collect();
    let (n, at) = parse_number(&s, styles, parse_decimal)?;
    s.get(at..).unwrap_or_default().iter().all(|&c| c == '\0').then_some(n)
}

/// Mono `float.TryParse(s, out)` (`NumberStyles.Float | AllowThousands`): `None` when it fails,
/// as for an out-of-range value; the trimmed `Infinity`, `-Infinity` and `NaN` symbols parse.
pub fn single(s: &str) -> Option<f32> {
    let parsed = try_string_to_number(s, FLOAT, false).and_then(|n| {
        let d = convert::number_to_double(&n);
        let f = if d == 0.0 { 0.0 } else { d } as f32;
        (d.is_finite() && f.is_finite()).then_some(f)
    });
    parsed.or_else(|| match s.trim() {
        "Infinity" => Some(f32::INFINITY),
        "-Infinity" => Some(f32::NEG_INFINITY),
        "NaN" => Some(f32::NAN),
        _ => None,
    })
}

/// Mono `decimal.TryParse(s, out)` (`NumberStyles.Number`).
pub fn decimal(s: &str) -> Option<Decimal> {
    convert::number_buffer_to_decimal(&try_string_to_number(s, NUMBER, true)?)
}

/// Facepunch `StringExtensions.ToFloat(StringView, def)`: `(float)decimal`, `def` when it fails.
pub fn to_float(s: &str, def: f32) -> f32 {
    decimal(s).map_or(def, |d| d.to_f64() as f32)
}

/// Facepunch `StringExtensions.ToVector3(StringView)`: `(`/`)`/space trimmed, three parts split at
/// the first space or comma (each then trimmed of both), fewer is the zero vector.
pub fn to_vector3(s: &str) -> [f32; 3] {
    let seps: &[char] = &[' ', ','];
    let s = s.trim_matches(&['(', ')', ' '][..]);
    let Some((x, rest)) = s.split_once(seps) else { return [0.0; 3] };
    let rest = rest.trim_matches(seps);
    let Some((y, z)) = rest.split_once(seps) else { return [0.0; 3] };
    [x, y, z].map(|p| to_float(p.trim_matches(seps), 0.0))
}

#[cfg(test)]
mod tests;
