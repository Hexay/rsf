//! Mono `int.TryParse` / `ulong.TryParse` (`NumberStyles.Integer`, invariant `+`/`-`): the
//! IntegerStyle fast paths of mscorlib `System.Number`.

fn is_white(c: char) -> bool {
    c == ' ' || ('\u{9}'..='\u{d}').contains(&c)
}

/// Shared shape of TryParseInt32IntegerStyle / TryParseUInt64IntegerStyle: white space, one sign,
/// ASCII digits, white space, then only NULs. `(negative, magnitude)`, the magnitude `None` past
/// `u64::MAX` (every such value overflows both).
fn integer(s: &str) -> Option<(bool, Option<u64>)> {
    let s: Vec<char> = s.chars().collect();
    let mut i = s.iter().take_while(|&&c| is_white(c)).count();
    let neg = s.get(i) == Some(&'-');
    if matches!(s.get(i), Some('-' | '+')) {
        i += 1;
    }
    let start = i;
    let mut mag = Some(0u64);
    while let Some(c) = s.get(i).filter(|c| c.is_ascii_digit()) {
        mag = mag.and_then(|m| m.checked_mul(10)).and_then(|m| m.checked_add(u64::from(*c as u8 - b'0')));
        i += 1;
    }
    if i == start {
        return None;
    }
    while s.get(i).is_some_and(|&c| is_white(c)) {
        i += 1;
    }
    s[i..].iter().all(|&c| c == '\0').then_some((neg, mag))
}

/// port: Number.TryParseInt32IntegerStyle — `int.TryParse(s, out)`; `None` on format or overflow.
pub fn int32(s: &str) -> Option<i32> {
    let (neg, mag) = integer(s)?;
    let m = i64::try_from(mag?).ok()?;
    i32::try_from(if neg { -m } else { m }).ok()
}

/// port: Number.TryParseUInt64IntegerStyle — `ulong.TryParse(s, out)`; a minus sign only on zero.
pub fn uint64(s: &str) -> Option<u64> {
    match integer(s)? {
        (true, Some(0)) => Some(0),
        (true, _) => None,
        (false, m) => m,
    }
}
