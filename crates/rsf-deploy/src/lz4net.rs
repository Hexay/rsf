//! lz4net's block codec as the server's x64 build runs it (`LZ4pn`): what a sculpture is stored and sent as.
//! Not today's LZ4: the crc of a stored block is on the wire, so the encoder has to pick the same matches.

/// Shorter inputs go through `LZ4_compress64kCtx_64`: a bigger table, so other matches.
const LIMIT_64K: usize = 65547;
const MF_LIMIT: usize = 12;
const LAST_LITERALS: usize = 5;
const MIN_LENGTH: usize = 13;
const MAX_DISTANCE: usize = 65535;

fn word(src: &[u8], at: usize) -> [u8; 4] {
    [src[at], src[at + 1], src[at + 2], src[at + 3]]
}

struct Table {
    slots: Vec<usize>,
    shift: u32,
}

impl Table {
    fn new(len: usize) -> Self {
        let bits = if len < LIMIT_64K { 13 } else { 12 };
        Self { slots: vec![0; 1 << bits], shift: 32 - bits }
    }

    /// The position last seen for `at`'s four bytes, now `at`.
    fn swap(&mut self, src: &[u8], at: usize) -> usize {
        let hash = u32::from_le_bytes(word(src, at)).wrapping_mul(2_654_435_761) >> self.shift;
        std::mem::replace(&mut self.slots[hash as usize], at)
    }

    /// `swap`, and whether what was there matches `at` within reach.
    fn find(&mut self, src: &[u8], at: usize) -> Option<usize> {
        let from = self.swap(src, at);
        (at - from <= MAX_DISTANCE && word(src, from) == word(src, at)).then_some(from)
    }
}

/// A length's bytes past the 15 its token holds.
fn put_length(out: &mut Vec<u8>, length: usize) {
    if let Some(mut rest) = length.checked_sub(15) {
        while rest > 254 {
            out.push(255);
            rest -= 255;
        }
        out.push(rest.to_le_bytes()[0]);
    }
}

fn nibble(length: usize) -> u8 {
    length.min(15).to_le_bytes()[0]
}

fn put_sequence(out: &mut Vec<u8>, literals: &[u8], distance: usize, matched: usize) {
    out.push(nibble(literals.len()) << 4 | nibble(matched - 4));
    put_length(out, literals.len());
    out.extend_from_slice(literals);
    out.extend_from_slice(&distance.to_le_bytes()[..2]);
    put_length(out, matched - 4);
}

/// The next match from `at` on, further apart the longer none is found: `(position, its source)`.
fn search(table: &mut Table, src: &[u8], mut at: usize) -> Option<(usize, usize)> {
    let mut tries = 67;
    loop {
        let next = at + (tries >> 6);
        tries += 1;
        if next > src.len() - MF_LIMIT {
            return None;
        }
        if let Some(from) = table.find(src, at) {
            return Some((at, from));
        }
        at = next;
    }
}

/// `LZ4Codec.Encode`
pub fn encode(src: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if src.is_empty() {
        return out;
    }
    let mut anchor = 0;
    if src.len() >= MIN_LENGTH {
        let mut table = Table::new(src.len());
        table.swap(src, 0);
        'blocks: while let Some((mut at, mut from)) = search(&mut table, src, anchor + 1) {
            while at > anchor && from > 0 && src[at - 1] == src[from - 1] {
                at -= 1;
                from -= 1;
            }
            loop {
                let end = src.len() - LAST_LITERALS;
                let more = src[at + 4..end].iter().zip(&src[from + 4..]).take_while(|(a, b)| a == b).count();
                put_sequence(&mut out, &src[anchor..at], at - from, more + 4);
                at += more + 4;
                anchor = at;
                if at > src.len() - MF_LIMIT {
                    break 'blocks;
                }
                table.swap(src, at - 2);
                match table.find(src, at) {
                    Some(f) => from = f,
                    None => break,
                }
            }
        }
    }
    let rest = &src[anchor..];
    out.push(nibble(rest.len()) << 4);
    put_length(&mut out, rest.len());
    out.extend_from_slice(rest);
    out
}

/// `LZ4Codec.Decode` with an unknown output length (`LZ4_uncompress_unknownOutputSize_64`), `None` where it
/// throws: a block must end in literals, its last 8 bytes and the output's last 12 hold no other sequence start,
/// and a zero offset passes.
// TODO(exact): a zero offset copies what the last decode left in `_decompressArr`; zeros here.
pub fn decode(src: &[u8], max: usize) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut at = 0;
    if src.is_empty() {
        return Some(out);
    }
    loop {
        let token = usize::from(*src.get(at)?);
        at += 1;
        let mut literals = token >> 4;
        if literals == 15 {
            literals += run_length(src, &mut at, src.len());
        }
        let end = out.len() + literals;
        if end + 12 > max || at + literals + 8 > src.len() {
            if end > max || at + literals != src.len() {
                return None;
            }
            out.extend_from_slice(&src[at..]);
            return Some(out);
        }
        out.extend_from_slice(&src[at..at + literals]);
        at += literals;
        let offset = usize::from(u16::from_le_bytes([src[at], src[at + 1]]));
        at += 2;
        let from = out.len().checked_sub(offset)?;
        let mut length = token & 15;
        if length == 15 {
            length += run_length(src, &mut at, src.len() - 6);
        }
        let end = out.len() + length + 4;
        if end + 5 > max {
            return None;
        }
        for i in from..from + length + 4 {
            out.push(out.get(i).copied().unwrap_or(0));
        }
    }
}

/// The bytes added to a length of 15, read below `end`: 255s and the first other one.
fn run_length(src: &[u8], at: &mut usize, end: usize) -> usize {
    let mut sum = 0;
    while *at < end {
        let b = src[*at];
        *at += 1;
        sum += usize::from(b);
        if b != 255 {
            break;
        }
    }
    sum
}
