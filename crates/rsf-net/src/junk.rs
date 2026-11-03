//! Adversarial client input: edge values and byte mutations, shared by `tools/fuzz` (ours only)
//! and the bots' `mutate` scenario (vanilla vs ours, docs/net/BOTFARM-RUN.md § Mutate).

/// A seeded generator; only `next_u64` is required.
pub trait JunkRng {
    fn next_u64(&mut self) -> u64;

    /// `[0, n)`; 0 when `n` is 0.
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u64() % n as u64) as usize }
    }

    /// `[lo, hi]`.
    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + self.below(hi.saturating_sub(lo) + 1)
    }

    fn chance(&mut self, p: f64) -> bool {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64 <= p
    }

    fn pick<'a, T>(&mut self, v: &'a [T]) -> Option<&'a T> {
        v.get(self.below(v.len()))
    }

    fn byte(&mut self) -> u8 {
        self.next_u64() as u8
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.byte()).collect()
    }
}

/// Floats a handler should survive: non-finite, huge, denormal, signed zero.
pub const FLOATS: [f32; 10] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    f32::MAX,
    f32::MIN,
    1e30,
    -1e30,
    f32::MIN_POSITIVE,
    -0.0,
    1e-45,
];

pub const INTS: [i64; 12] = [
    0,
    -1,
    1,
    i32::MAX as i64,
    i32::MIN as i64,
    u32::MAX as i64,
    i64::MAX,
    i64::MIN,
    i16::MAX as i64,
    255,
    65_536,
    1 << 31,
];

/// Console argument words: number edges, non-finite spellings, quoting, separators, unicode.
pub const WORDS: &[&str] = &[
    "", "0", "-1", "1", "2147483647", "2147483648", "-2147483649", "4294967296", "9223372036854775807",
    "NaN", "nan", "inf", "-Infinity", "1e40", "-0", "0x10", "1.5", "true", "\"\"", "\"", "main", "belt", "wear",
    "3", "99999999", "-99999999", ",", "1,2", "NaN,NaN,NaN", "1e38,1e38,1e38", "0,-1e9,0", "\u{0}", "\u{202e}",
    "ﾟ", "🦀", "\\", "%s%n", "\r\n",
];

/// One byte-level mutation of `p` past offset `keep` (a header left alone); its name.
pub fn mutate<R: JunkRng>(rng: &mut R, p: &mut Vec<u8>, keep: usize, other: Option<&[u8]>) -> &'static str {
    let keep = keep.min(p.len());
    let body = p.len() - keep;
    match rng.below(10) {
        0 => {
            for _ in 0..rng.range(1, 8) {
                if p.len() > keep {
                    let i = keep + rng.below(body);
                    p[i] ^= 1 << rng.below(8);
                }
            }
            "bitflip"
        }
        1 => {
            p.truncate(keep + rng.below(body + 1));
            "truncate"
        }
        2 => {
            let n = if rng.chance(0.1) { rng.range(4096, 300_000) } else { rng.range(1, 64) };
            p.extend(rng.bytes(n));
            "extend"
        }
        3 if body >= 4 => {
            let i = keep + rng.below(body - 3);
            let f = *rng.pick(&FLOATS).unwrap_or(&f32::NAN);
            p[i..i + 4].copy_from_slice(&f.to_le_bytes());
            "float-edge"
        }
        4 if body >= 4 => {
            let wide = body >= 8 && rng.chance(0.5);
            let v = *rng.pick(&INTS).unwrap_or(&-1);
            let i = keep + rng.below(body - if wide { 7 } else { 3 });
            if wide {
                p[i..i + 8].copy_from_slice(&v.to_le_bytes());
            } else {
                p[i..i + 4].copy_from_slice(&(v as i32).to_le_bytes());
            }
            "int-edge"
        }
        5 => {
            let i = keep + rng.below(body + 1);
            p.insert(i, rng.byte());
            "insert"
        }
        6 if body > 0 => {
            p.remove(keep + rng.below(body));
            "delete"
        }
        // A u32 that a string/bytes reader would take as a length.
        7 if body >= 4 => {
            let i = keep + rng.below(body - 3);
            let n: u32 = *rng.pick(&[0x7FFF_FFFF, 0xFFFF_FFFF, 0x1_0000, 1_000_000, 4097]).unwrap_or(&u32::MAX);
            p[i..i + 4].copy_from_slice(&n.to_le_bytes());
            "length-edge"
        }
        8 if other.is_some_and(|o| o.len() > keep) => {
            let o = other.unwrap_or_default();
            let cut = keep + rng.below(body + 1);
            let from = keep + rng.below(o.len() - keep);
            p.truncate(cut);
            p.extend_from_slice(&o[from..]);
            "splice"
        }
        _ => {
            let v = rng.byte();
            if p.len() > keep {
                let i = keep + rng.below(body);
                p[i] = v;
            }
            "byte"
        }
    }
}

/// Protobuf junk: field 1..20 tags of every wire type with random payloads; empty (the valid
/// default) half the time unless `adversarial`.
pub fn proto_fields<R: JunkRng>(rng: &mut R, adversarial: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if !adversarial && rng.chance(0.5) {
        return out;
    }
    for _ in 0..rng.range(1, 8) {
        let field = rng.range(1, 20) as u8;
        match rng.below(3) {
            0 => {
                out.push(field << 3);
                out.extend(std::iter::repeat_n(0xFF, rng.below(10)));
                out.push(0x01);
            }
            1 => {
                out.push(field << 3 | 5);
                out.extend(f32::NAN.to_le_bytes());
            }
            _ => {
                let n = rng.below(40);
                out.push(field << 3 | 2);
                out.push(if adversarial { 0x7F } else { n as u8 });
                out.extend(rng.bytes(n));
            }
        }
    }
    out
}
