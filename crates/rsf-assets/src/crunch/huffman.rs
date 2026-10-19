// Vendored from texture2ddecoder 0.1.2 (MIT OR Apache-2.0); provenance in crunch/mod.rs.
//! crnlib's static Huffman model: canonical code sizes plus a fast lookup table.

pub(super) const MAX_EXPECTED_CODE_SIZE: usize = 16;
pub(super) const MAX_SUPPORTED_SYMS: usize = 8192;
const MAX_TABLE_BITS: u32 = 11;

#[derive(Default)]
pub(super) struct Tables {
    pub table_bits: u32,
    pub table_max_code: u32,
    pub decode_start_code_size: u32,
    /// Index `MAX_EXPECTED_CODE_SIZE` is a sentinel that ends the slow-path search.
    pub max_codes: [u32; MAX_EXPECTED_CODE_SIZE + 1],
    pub val_ptrs: [i32; MAX_EXPECTED_CODE_SIZE + 1],
    /// `symbol | code_size << 16` per `table_bits`-wide prefix.
    pub lookup: Vec<u32>,
    pub sorted_symbol_order: Vec<u16>,
}

#[derive(Default)]
pub(super) struct Model {
    pub total_syms: u32,
    pub code_sizes: Vec<u8>,
    pub tables: Tables,
}

fn ceil_log2(v: u32) -> u32 {
    let l = v.ilog2();
    if v > 1 << l { l + 1 } else { l }
}

impl Model {
    /// Builds the decoder tables from `code_sizes`; false when the code is malformed.
    pub fn prepare_decoder_tables(&mut self) -> bool {
        let total = self.code_sizes.len();
        if !(1..=MAX_SUPPORTED_SYMS).contains(&total) {
            return false;
        }
        self.total_syms = total as u32;
        let table_bits = if total > 16 {
            (1 + ceil_log2(total as u32)).min(MAX_TABLE_BITS)
        } else {
            0
        };
        self.tables.init(&self.code_sizes, table_bits)
    }
}

impl Tables {
    fn init(&mut self, code_sizes: &[u8], mut table_bits: u32) -> bool {
        if code_sizes.is_empty() || table_bits > MAX_TABLE_BITS {
            return false;
        }
        let mut num_codes = [0u32; MAX_EXPECTED_CODE_SIZE + 1];
        for &c in code_sizes {
            if c as usize > MAX_EXPECTED_CODE_SIZE {
                return false;
            }
            if c != 0 {
                num_codes[c as usize] += 1;
            }
        }

        let mut min_codes = [0u32; MAX_EXPECTED_CODE_SIZE];
        let mut sorted_positions = [0u32; MAX_EXPECTED_CODE_SIZE + 1];
        let (mut cur_code, mut total_used) = (0u32, 0u32);
        let (mut min_code_size, mut max_code_size) = (u32::MAX, 0u32);
        for i in 1..=MAX_EXPECTED_CODE_SIZE {
            let n = num_codes[i];
            if n == 0 {
                self.max_codes[i - 1] = 0;
            } else {
                min_code_size = min_code_size.min(i as u32);
                max_code_size = max_code_size.max(i as u32);
                min_codes[i - 1] = cur_code;
                let last = cur_code + n - 1;
                self.max_codes[i - 1] = 1 + ((last << (16 - i)) | ((1 << (16 - i)) - 1));
                self.val_ptrs[i - 1] = total_used as i32;
                sorted_positions[i] = total_used;
                cur_code += n;
                total_used += n;
            }
            cur_code <<= 1;
        }

        self.sorted_symbol_order = vec![0; total_used as usize];
        for (sym, &c) in code_sizes.iter().enumerate() {
            if c != 0 {
                let pos = sorted_positions[c as usize];
                sorted_positions[c as usize] += 1;
                if pos >= total_used {
                    return false;
                }
                self.sorted_symbol_order[pos as usize] = sym as u16;
            }
        }

        if table_bits <= min_code_size {
            table_bits = 0;
        }
        self.table_bits = table_bits;
        if table_bits != 0 && !self.fill_lookup(code_sizes, &num_codes, &min_codes) {
            return false;
        }

        for (v, &m) in self.val_ptrs.iter_mut().zip(&min_codes) {
            *v -= m as i32;
        }
        self.table_max_code = 0;
        self.decode_start_code_size = min_code_size;
        if table_bits != 0
            && let Some(i) = (1..=table_bits).rev().find(|&i| num_codes[i as usize] != 0)
        {
            self.table_max_code = self.max_codes[i as usize - 1];
            self.decode_start_code_size = (table_bits + 1..=max_code_size)
                .find(|&j| num_codes[j as usize] != 0)
                .unwrap_or(table_bits + 1);
        }
        self.max_codes[MAX_EXPECTED_CODE_SIZE] = u32::MAX;
        self.val_ptrs[MAX_EXPECTED_CODE_SIZE] = 0xFFFFF;
        true
    }

    fn fill_lookup(&mut self, code_sizes: &[u8], num_codes: &[u32], min_codes: &[u32]) -> bool {
        let bits = self.table_bits;
        self.lookup = vec![0; 1 << bits];
        for size in 1..=bits {
            if num_codes[size as usize] == 0 {
                continue;
            }
            let fill = bits - size;
            let min_code = min_codes[size as usize - 1];
            let k = self.max_codes[size as usize - 1];
            let max_code = if k == 0 {
                u32::MAX
            } else {
                (k - 1) >> (16 - size)
            };
            let val_ptr = self.val_ptrs[size as usize - 1] as u32;
            for code in min_code..=max_code {
                let Some(&sym) = self
                    .sorted_symbol_order
                    .get((val_ptr + code - min_code) as usize)
                else {
                    return false;
                };
                if code_sizes[sym as usize] as u32 != size {
                    return false;
                }
                for j in 0..1u32 << fill {
                    let t = j + (code << fill);
                    if t >= 1 << bits {
                        return false;
                    }
                    self.lookup[t as usize] = sym as u32 | (size << 16);
                }
            }
        }
        true
    }
}
