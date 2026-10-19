// Vendored from texture2ddecoder 0.1.2 (MIT OR Apache-2.0); provenance in crunch/mod.rs.
//! crnlib's symbol codec: an MSB-first bit reader with Huffman decode and model transmission.

use super::Error;
use super::huffman::{MAX_EXPECTED_CODE_SIZE, MAX_SUPPORTED_SYMS, Model};

const MAX_CODELENGTH_CODES: usize = 21;
const SMALL_ZERO_RUN: usize = 17;
const LARGE_ZERO_RUN: usize = 18;
const SMALL_REPEAT: usize = 19;
const LARGE_REPEAT: usize = 20;
/// The order in which code-length code sizes are transmitted.
const MOST_PROBABLE_CODELENGTH_CODES: [u8; MAX_CODELENGTH_CODES] = [
    17, 18, 19, 20, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15, 16,
];

const CORRUPT: Error = Error("corrupt crunch symbol stream");

pub(super) struct Codec<'a> {
    buf: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_count: i32,
}

impl<'a> Codec<'a> {
    /// A reader over `data[ofs..ofs + size]`.
    pub fn start(data: &'a [u8], ofs: u32, size: u32) -> Result<Self, Error> {
        let (ofs, size) = (ofs as usize, size as usize);
        if size == 0 {
            return Err(Error("empty crunch stream"));
        }
        let buf = data
            .get(ofs..ofs + size)
            .ok_or(Error("crunch stream out of bounds"))?;
        Ok(Self {
            buf,
            pos: 0,
            bit_buf: 0,
            bit_count: 0,
        })
    }

    /// Bytes past the end read as zero (crnlib's C++ behaviour); a valid stream never uses them.
    fn next_byte(&mut self) -> u32 {
        match self.buf.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                b as u32
            }
            None => 0,
        }
    }

    fn get_bits(&mut self, n: u32) -> Result<u32, Error> {
        while self.bit_count < n as i32 {
            let c = self.next_byte();
            self.bit_count += 8;
            if self.bit_count > 32 {
                return Err(CORRUPT);
            }
            self.bit_buf |= c << (32 - self.bit_count);
        }
        let out = self.bit_buf.checked_shr(32 - n).unwrap_or(0);
        self.bit_buf = self.bit_buf.checked_shl(n).unwrap_or(0);
        self.bit_count -= n as i32;
        Ok(out)
    }

    pub fn bits(&mut self, n: u32) -> Result<u32, Error> {
        match n {
            0 => Ok(0),
            1..=16 => self.get_bits(n),
            _ => Ok((self.get_bits(n - 16)? << 16) | self.get_bits(16)?),
        }
    }

    pub fn decode(&mut self, model: &Model) -> Result<u32, Error> {
        let t = &model.tables;
        if self.bit_count < 24 {
            if self.bit_count < 16 {
                let c = (self.next_byte() << 8) | self.next_byte();
                self.bit_count += 16;
                self.bit_buf |= c << (32 - self.bit_count);
            } else {
                let c = self.next_byte();
                self.bit_count += 8;
                self.bit_buf |= c << (32 - self.bit_count);
            }
        }
        let k = (self.bit_buf >> 16) + 1;
        let (sym, len);
        if k <= t.table_max_code {
            let e = t.lookup[(self.bit_buf >> (32 - t.table_bits)) as usize];
            sym = e & 0xFFFF;
            len = e >> 16;
            if model.code_sizes.get(sym as usize).map(|&s| s as u32) != Some(len) {
                return Err(CORRUPT);
            }
        } else {
            let mut l = t.decode_start_code_size;
            loop {
                let max = t
                    .max_codes
                    .get((l as usize).wrapping_sub(1))
                    .ok_or(CORRUPT)?;
                if k <= *max {
                    break;
                }
                l += 1;
            }
            len = l;
            let at = t.val_ptrs[l as usize - 1] + (self.bit_buf >> (32 - l)) as i32;
            if at < 0 || at as u32 >= model.total_syms {
                return Err(CORRUPT);
            }
            sym = *t.sorted_symbol_order.get(at as usize).ok_or(CORRUPT)? as u32;
        }
        self.bit_buf = self.bit_buf.checked_shl(len).unwrap_or(0);
        self.bit_count -= len as i32;
        Ok(sym)
    }

    /// Reads a model's code sizes (themselves Huffman-coded with run-length codes).
    pub fn receive_model(&mut self) -> Result<Model, Error> {
        let mut model = Model::default();
        let total = self.bits(u32::BITS - (MAX_SUPPORTED_SYMS as u32).leading_zeros())?;
        model.code_sizes = vec![0; total as usize];
        let sent = self.bits(5)? as usize;
        if !(1..=MAX_CODELENGTH_CODES).contains(&sent) {
            return Err(CORRUPT);
        }
        let mut lengths = Model {
            code_sizes: vec![0; MAX_CODELENGTH_CODES],
            ..Model::default()
        };
        for &code in &MOST_PROBABLE_CODELENGTH_CODES[..sent] {
            lengths.code_sizes[code as usize] = self.bits(3)? as u8;
        }
        if !lengths.prepare_decoder_tables() {
            return Err(CORRUPT);
        }
        let mut ofs = 0usize;
        while ofs < total as usize {
            let remaining = total as usize - ofs;
            let code = self.decode(&lengths)? as usize;
            let run = match code {
                0..=MAX_EXPECTED_CODE_SIZE => {
                    model.code_sizes[ofs] = code as u8;
                    ofs += 1;
                    continue;
                }
                SMALL_ZERO_RUN => self.bits(3)? as usize + 3,
                LARGE_ZERO_RUN => self.bits(7)? as usize + 11,
                SMALL_REPEAT => self.bits(2)? as usize + 3,
                LARGE_REPEAT => self.bits(6)? as usize + 7,
                _ => return Err(CORRUPT),
            };
            if run > remaining {
                return Err(CORRUPT);
            }
            if matches!(code, SMALL_REPEAT | LARGE_REPEAT) {
                let prev = match ofs.checked_sub(1) {
                    Some(p) if model.code_sizes[p] != 0 => model.code_sizes[p],
                    _ => return Err(CORRUPT),
                };
                model.code_sizes[ofs..ofs + run].fill(prev);
            }
            ofs += run;
        }
        if !model.prepare_decoder_tables() {
            return Err(CORRUPT);
        }
        Ok(model)
    }
}
