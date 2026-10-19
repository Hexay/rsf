//! Unity's per-variant parameter blob (`m_ParameterBlobIndices`), reverse-engineered on this
//! install: little-endian u32s, strings as `u32 length` + bytes padded to 4. Layout:
//!
//! ```text
//! u32 magic 0x0C0A75BA (202012090)
//! u32 n                       constant buffers + 1
//! u32 x4                      always 0 here (global non-buffer params, unseen)
//! (n - 1) x cbuffer           name, u32 size, u32 count, count x param, u32 count, count x struct
//!     param                   name, u32 type, rows, cols, is_matrix, array, offset
//!     struct                  name, u32 offset, array, stride, count, count x param (relative)
//! u32 count, count x resource name, u32 kind, then
//!     kind 0 texture          i32 slot, i32 sampler slot (-1 shared), u32 dim * 2
//!     kind 1 cbuffer binding  i32 slot, u32 array
//!     kind 2 buffer           i32 slot, u32 array
//!     kind 4 inline sampler   i32 slot, u32 sampler state (name empty)
//! ```
//!
//! [`parse`] fails unless it consumes the blob exactly, which is how the layout was checked
//! (`shader-oracle layouts` runs it over every variant of the install).

use super::params::{CBuffer, Field, Layout, ParamType, TextureSlot};
use std::io;

pub const MAGIC: u32 = 0x0C0A_75BA;

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

struct Cur<'a> {
    b: &'a [u8],
    at: usize,
}

impl Cur<'_> {
    fn u32(&mut self) -> io::Result<u32> {
        let s = self
            .b
            .get(self.at..self.at + 4)
            .ok_or_else(|| bad(format!("param blob: read past end at {}", self.at)))?;
        self.at += 4;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn i32(&mut self) -> io::Result<i32> {
        Ok(self.u32()? as i32)
    }

    fn string(&mut self) -> io::Result<String> {
        let len = self.u32()? as usize;
        if len > 1024 {
            return Err(bad(format!(
                "param blob: string length {len} at {}",
                self.at
            )));
        }
        let s = self
            .b
            .get(self.at..self.at + len)
            .ok_or_else(|| bad("param blob: string past end"))?;
        self.at += len.next_multiple_of(4);
        Ok(String::from_utf8_lossy(s).into_owned())
    }

    fn param(&mut self, base: u32) -> io::Result<Field> {
        let name = self.string()?;
        let (ty, rows, cols, is_matrix, array, offset) = (
            self.u32()?,
            self.u32()?,
            self.u32()?,
            self.u32()?,
            self.u32()?,
            self.u32()?,
        );
        if is_matrix > 1 || !(1..=4).contains(&rows) || !(1..=4).contains(&cols) {
            return Err(bad(format!("param blob: odd field {name} {rows}x{cols}")));
        }
        Ok(Field {
            name,
            offset: base + offset,
            rows,
            cols,
            array,
            ty: ParamType::from_i64(ty as i64),
        })
    }
}

/// A variant's own parameters: buffers with their fields, textures, inline samplers, and the
/// bindings of constant buffers and structured buffers as (name, slot).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BlobParams {
    pub layout: Layout,
    pub bindings: Vec<(String, i32)>,
    pub buffers: Vec<(String, i32)>,
}

pub fn parse(b: &[u8]) -> io::Result<BlobParams> {
    let mut c = Cur { b, at: 0 };
    if c.u32()? != MAGIC {
        return Err(bad("param blob: bad magic"));
    }
    let n = c.u32()?;
    for _ in 0..4 {
        let z = c.u32()?;
        if z != 0 {
            return Err(bad(format!("param blob: header word {z} (expected 0)")));
        }
    }
    let mut out = BlobParams::default();
    for _ in 1..n {
        let name = c.string()?;
        let size = c.u32()?;
        let count = c.u32()?;
        let mut fields = (0..count)
            .map(|_| c.param(0))
            .collect::<io::Result<Vec<_>>>()?;
        for _ in 0..c.u32()? {
            let sname = c.string()?;
            let (offset, array, stride, members) = (c.u32()?, c.u32()?, c.u32()?, c.u32()?);
            for _ in 0..members {
                let mut f = c.param(offset)?;
                f.name = format!("{sname}.{}", f.name);
                f.array = f.array.max(array);
                fields.push(f);
            }
            // The whole struct array as one field, so register coverage sees every element.
            fields.push(Field {
                name: sname,
                offset,
                rows: 1,
                cols: 4,
                array: (stride * array.max(1)).div_ceil(16),
                ty: ParamType::Other(-1),
            });
        }
        fields.sort_by_key(|f| f.offset);
        out.layout.cbuffers.push(CBuffer {
            name,
            slot: -1,
            size,
            fields,
        });
    }
    for _ in 0..c.u32()? {
        let name = c.string()?;
        let kind = c.u32()?;
        let (slot, a) = (c.i32()?, c.i32()?);
        match kind {
            0 => out.layout.textures.push(TextureSlot {
                name,
                slot,
                sampler: a,
                dim: c.i32()? >> 1,
            }),
            1 => out.bindings.push((name, slot)),
            2 => out.buffers.push((name, slot)),
            4 => out.layout.samplers.push((a as i64, slot)),
            k => return Err(bad(format!("param blob: resource {name:?} of kind {k}"))),
        }
    }
    if c.at != b.len() {
        return Err(bad(format!(
            "param blob: {} of {} bytes consumed",
            c.at,
            b.len()
        )));
    }
    for (name, slot) in &out.bindings {
        if let Some(cb) = out.layout.cbuffers.iter_mut().find(|c| &c.name == name) {
            cb.slot = *slot;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(b: &mut Vec<u8>, w: &[u32]) {
        w.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
    }

    fn string(b: &mut Vec<u8>, s: &str) {
        words(b, &[s.len() as u32]);
        b.extend_from_slice(s.as_bytes());
        b.resize(b.len().next_multiple_of(4), 0);
    }

    /// One buffer (a float4 and a struct), a texture, its binding and an inline sampler.
    fn blob() -> Vec<u8> {
        let mut b = Vec::new();
        words(&mut b, &[MAGIC, 2, 0, 0, 0, 0]);
        string(&mut b, "UnityPerMaterial");
        words(&mut b, &[64, 1]);
        string(&mut b, "_Color");
        words(&mut b, &[0, 1, 4, 0, 0, 16]);
        words(&mut b, &[1]);
        string(&mut b, "S");
        words(&mut b, &[32, 2, 16, 1]);
        string(&mut b, "m");
        words(&mut b, &[0, 1, 4, 0, 0, 0]);
        words(&mut b, &[3]);
        string(&mut b, "_MainTex");
        words(&mut b, &[0, 3, 1, 4]);
        string(&mut b, "UnityPerMaterial");
        words(&mut b, &[1, 2, 0]);
        string(&mut b, "");
        words(&mut b, &[4, 5, 86]);
        b
    }

    #[test]
    fn decodes_buffers_structs_textures_and_samplers() -> io::Result<()> {
        let p = parse(&blob())?;
        let cb = &p.layout.cbuffers[0];
        assert_eq!((cb.name.as_str(), cb.slot, cb.size), ("UnityPerMaterial", 2, 64));
        assert_eq!(cb.field_at(20).map(|f| f.name.as_str()), Some("_Color"));
        assert_eq!(cb.field_at(32).map(|f| f.name.as_str()), Some("S.m"));
        assert!(cb.fields.iter().any(|f| f.name == "S" && f.span() == 32));
        let t = &p.layout.textures[0];
        assert_eq!((t.name.as_str(), t.slot, t.sampler, t.dim), ("_MainTex", 3, 1, 2));
        assert_eq!(p.layout.samplers, vec![(86, 5)]);
        Ok(())
    }

    #[test]
    fn rejects_trailing_bytes() {
        let mut b = blob();
        b.extend_from_slice(&[0; 4]);
        assert!(parse(&b).is_err());
    }
}
