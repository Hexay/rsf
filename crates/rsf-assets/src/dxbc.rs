//! D3D11 shader bytecode containers (DXBC): chunk table, the RDEF reflection chunk (constant
//! buffers with variable offsets, resource bindings) and the I/O signatures. Unity's player
//! builds strip RDEF (their parameter names live in the Shader object instead). The instruction
//! stream (SHEX/SHDR) is left to an external disassembler (`fxc /dumpbin`); see
//! docs/client/FIDELITY.md § Offline shader bytecode.

use std::fmt::Write as _;
use std::io;

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn u32_at(b: &[u8], at: usize) -> io::Result<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| bad(format!("read past end at {at}")))
}

fn u16_at(b: &[u8], at: usize) -> io::Result<u16> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| bad(format!("read past end at {at}")))
}

fn cstr(b: &[u8], at: usize) -> String {
    let s = b.get(at..).unwrap_or_default();
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf8_lossy(&s[..end]).into_owned()
}

/// The first DXBC container in `bytes` (Unity prefixes its programs with a small header), sliced
/// to the container's own size.
pub fn find_container(bytes: &[u8]) -> Option<&[u8]> {
    let at = bytes.windows(4).position(|w| w == b"DXBC")?;
    let size = u32_at(bytes, at + 24).ok()? as usize;
    bytes.get(at..at + size)
}

/// `(fourcc, chunk data)` of every chunk.
pub fn chunks(dxbc: &[u8]) -> io::Result<Vec<([u8; 4], &[u8])>> {
    if dxbc.get(..4) != Some(b"DXBC") {
        return Err(bad("no DXBC magic"));
    }
    let count = u32_at(dxbc, 28)? as usize;
    (0..count.min(64))
        .map(|i| {
            let off = u32_at(dxbc, 32 + i * 4)? as usize;
            let tag: [u8; 4] = dxbc
                .get(off..off + 4)
                .and_then(|t| t.try_into().ok())
                .ok_or_else(|| bad("chunk header past end"))?;
            let len = u32_at(dxbc, off + 4)? as usize;
            let data = dxbc
                .get(off + 8..off + 8 + len)
                .ok_or_else(|| bad("chunk past end"))?;
            Ok((tag, data))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub offset: u32,
    pub size: u32,
    /// `D3D_SHADER_VARIABLE_CLASS` / `_TYPE`, rows, columns, array elements.
    pub class: u16,
    pub kind: u16,
    pub rows: u16,
    pub cols: u16,
    pub elements: u16,
    pub used: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstantBuffer {
    pub name: String,
    pub size: u32,
    pub variables: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub name: String,
    /// `D3D_SHADER_INPUT_TYPE`: 0 cbuffer, 2 texture, 3 sampler, ...
    pub kind: u32,
    pub dimension: u32,
    pub slot: u32,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reflection {
    pub target: String,
    pub creator: String,
    pub buffers: Vec<ConstantBuffer>,
    pub bindings: Vec<Binding>,
}

/// Parses an RDEF chunk.
pub fn parse_rdef(c: &[u8]) -> io::Result<Reflection> {
    let (cb_count, cb_off) = (u32_at(c, 0)? as usize, u32_at(c, 4)? as usize);
    let (bind_count, bind_off) = (u32_at(c, 8)? as usize, u32_at(c, 12)? as usize);
    let (minor, major) = (
        c.get(16).copied().unwrap_or(0),
        c.get(17).copied().unwrap_or(0),
    );
    let program = u16_at(c, 18)?;
    let stage = match program {
        0xFFFF => "ps",
        0xFFFE => "vs",
        0x4753 => "gs",
        0x4853 => "hs",
        0x4453 => "ds",
        0x4353 => "cs",
        _ => "?s",
    };
    let sm5 = major >= 5;
    let mut r = Reflection {
        target: format!("{stage}_{major}_{minor}"),
        creator: cstr(c, u32_at(c, 24)? as usize),
        ..Default::default()
    };
    for i in 0..bind_count.min(256) {
        let b = bind_off + i * 32;
        r.bindings.push(Binding {
            name: cstr(c, u32_at(c, b)? as usize),
            kind: u32_at(c, b + 4)?,
            dimension: u32_at(c, b + 12)?,
            slot: u32_at(c, b + 20)?,
            count: u32_at(c, b + 24)?,
        });
    }
    let var_stride = if sm5 { 40 } else { 24 };
    for i in 0..cb_count.min(64) {
        let b = cb_off + i * 24;
        let (vars, var_off) = (u32_at(c, b + 4)? as usize, u32_at(c, b + 8)? as usize);
        let mut variables = Vec::new();
        for j in 0..vars.min(1024) {
            let v = var_off + j * var_stride;
            let t = u32_at(c, v + 16)? as usize;
            variables.push(Variable {
                name: cstr(c, u32_at(c, v)? as usize),
                offset: u32_at(c, v + 4)?,
                size: u32_at(c, v + 8)?,
                used: u32_at(c, v + 12)? & 2 != 0,
                class: u16_at(c, t)?,
                kind: u16_at(c, t + 2)?,
                rows: u16_at(c, t + 4)?,
                cols: u16_at(c, t + 6)?,
                elements: u16_at(c, t + 8)?,
            });
        }
        r.buffers.push(ConstantBuffer {
            name: cstr(c, u32_at(c, b)? as usize),
            size: u32_at(c, b + 12)?,
            variables,
        });
    }
    Ok(r)
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignatureElement {
    pub semantic: String,
    pub index: u32,
    pub register: u32,
    pub mask: u8,
}

/// Parses ISGN/OSGN (24-byte elements); other signature layouts give an empty list.
pub fn parse_signature(c: &[u8]) -> io::Result<Vec<SignatureElement>> {
    let count = u32_at(c, 0)? as usize;
    (0..count.min(64))
        .map(|i| {
            let e = 8 + i * 24;
            Ok(SignatureElement {
                semantic: cstr(c, u32_at(c, e)? as usize),
                index: u32_at(c, e + 4)?,
                register: u32_at(c, e + 16)?,
                mask: c.get(e + 20).copied().unwrap_or(0),
            })
        })
        .collect()
}

/// A readable summary: target, signatures, constant buffers with offsets, bindings.
pub fn describe(dxbc: &[u8]) -> io::Result<String> {
    let mut s = String::new();
    for (tag, data) in chunks(dxbc)? {
        let name = String::from_utf8_lossy(&tag).into_owned();
        match &tag {
            b"RDEF" => {
                let r = parse_rdef(data)?;
                let _ = writeln!(s, "target {} ({})", r.target, r.creator);
                for b in &r.buffers {
                    let _ = writeln!(s, "cbuffer {} ({} bytes)", b.name, b.size);
                    for v in &b.variables {
                        let arr = if v.elements > 0 {
                            format!("[{}]", v.elements)
                        } else {
                            String::new()
                        };
                        let _ = writeln!(
                            s,
                            "  +{:<5} {:>4} B  {}{arr}  {}x{}{}",
                            v.offset,
                            v.size,
                            v.name,
                            v.rows,
                            v.cols,
                            if v.used { "" } else { "  (unused)" }
                        );
                    }
                }
                for b in &r.bindings {
                    let kind = match b.kind {
                        0 => "cbuffer",
                        2 => "texture",
                        3 => "sampler",
                        _ => "resource",
                    };
                    let _ = writeln!(s, "bind {kind} {} slot {} x{}", b.name, b.slot, b.count);
                }
            }
            b"ISGN" | b"OSGN" => {
                for e in parse_signature(data)? {
                    let _ = writeln!(
                        s,
                        "{name} {}{} reg {} mask {:04b}",
                        e.semantic, e.index, e.register, e.mask
                    );
                }
            }
            _ => {
                let _ = writeln!(s, "chunk {name} {} bytes", data.len());
            }
        }
    }
    Ok(s)
}

#[cfg(test)]
#[path = "dxbc_tests.rs"]
mod tests;
