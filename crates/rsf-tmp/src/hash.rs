//! `TMP_TextUtilities` hashes over UTF-16 units.

/// port: TMP_TextUtilities.ToUpperFast
pub fn to_upper_fast(c: u16) -> u16 {
    match c {
        0..=31 | 34 | 39 | 92 | 127 => 45,
        97..=122 => c - 32,
        _ => c,
    }
}

/// port: TMP_TextUtilities.GetHashCode
pub fn get_hash_code_utf16(s: &[u16]) -> i32 {
    s.iter().fold(0i32, |hash, &c| (hash.wrapping_shl(5).wrapping_add(hash)) ^ to_upper_fast(c) as i32)
}

/// port: TMP_TextUtilities.GetHashCode
pub fn get_hash_code(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |hash, c| (hash.wrapping_shl(5).wrapping_add(hash)) ^ to_upper_fast(c) as i32)
}

/// port: TMP_TextUtilities.GetSimpleHashCode
pub fn get_simple_hash_code_utf16(s: &[u16]) -> i32 {
    s.iter().fold(0i32, |hash, &c| (hash.wrapping_shl(5).wrapping_add(hash)) ^ c as i32)
}

/// port: TMP_TextUtilities.GetSimpleHashCode
pub fn get_simple_hash_code(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |hash, c| (hash.wrapping_shl(5).wrapping_add(hash)) ^ c as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_folds_only_in_the_upper_hash() {
        assert_eq!(get_hash_code("ab"), get_hash_code("AB"));
        assert_eq!(get_hash_code("AB"), ((65 << 5) + 65) ^ 66);
        assert_ne!(get_simple_hash_code("ab"), get_simple_hash_code("AB"));
        assert_eq!(get_hash_code(""), 0);
    }
}
