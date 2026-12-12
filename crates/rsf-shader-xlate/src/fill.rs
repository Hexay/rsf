//! Constant-buffer bytes from named values, by a variant's layout (`rsf_assets::shader::params`).

use rsf_assets::shader::params::{CBuffer, Field, ParamType};

/// Values by field name, one `[f32; 4]` per register (`None` = zero).
pub type Globals<'a> = &'a dyn Fn(&str) -> Option<Vec<[f32; 4]>>;

/// Writes `values` (one per register) into `f`'s span of `buf`; integer fields get the value
/// converted, not reinterpreted.
pub fn put(buf: &mut [u8], f: &Field, values: &[[f32; 4]]) {
    let regs = if f.rows > 1 { f.cols.max(f.rows) } else { 1 } * f.array.max(1);
    for (r, val) in values.iter().take(regs as usize).enumerate() {
        let at = (f.offset + 16 * r as u32) as usize;
        let n = if f.rows > 1 || f.array > 1 {
            4
        } else {
            f.cols as usize
        };
        for (c, x) in val.iter().take(n).enumerate() {
            let bytes = match f.ty {
                ParamType::Int | ParamType::Bool | ParamType::UInt | ParamType::Short => {
                    (*x as i32).to_le_bytes() // as-ok: shader constant
                }
                _ => x.to_le_bytes(),
            };
            if let Some(dst) = buf.get_mut(at + 4 * c..at + 4 * c + 4) {
                dst.copy_from_slice(&bytes);
            }
        }
    }
}

/// The bytes of `cb`, at least `min_bytes` long: every field from `globals`, else zero.
pub fn globals(cb: &CBuffer, min_bytes: u32, globals: Globals<'_>) -> Vec<u8> {
    let mut buf = vec![0u8; cb.size.max(min_bytes).max(16) as usize];
    for f in &cb.fields {
        if let Some(v) = globals(&f.name) {
            put(&mut buf, f, &v);
        }
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, offset: u32, cols: u32, ty: ParamType) -> Field {
        Field {
            name: name.into(),
            offset,
            rows: 1,
            cols,
            array: 0,
            ty,
        }
    }

    #[test]
    fn fields_land_at_their_offsets() {
        let cb = CBuffer {
            name: "$Globals".into(),
            slot: 0,
            size: 32,
            fields: vec![
                field("_A", 0, 4, ParamType::Float),
                field("_B", 16, 1, ParamType::Float),
                field("_I", 20, 1, ParamType::Int),
            ],
        };
        let bytes = globals(&cb, 48, &|n| match n {
            "_A" => Some(vec![[1.0, 2.0, 3.0, 4.0]]),
            "_B" => Some(vec![[5.0, 9.0, 9.0, 9.0]]),
            "_I" => Some(vec![[7.0; 4]]),
            _ => None,
        });
        assert_eq!(bytes.len(), 48);
        let f = |at: usize| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        assert_eq!((f(0), f(12), f(16)), (1.0, 4.0, 5.0));
        assert_eq!(bytes[20..28], [7, 0, 0, 0, 0, 0, 0, 0]);
    }
}
