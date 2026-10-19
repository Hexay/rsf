//! A Shader's compiled programs (Unity 2022 layout, D3D11 only in this install). The blob is LZ4
//! segments per platform; segment 0 is a table of `(offset, length, segment)` per blob index.
//! Each pass stage lists its variants per graphics tier in `m_PlayerSubPrograms[tier][i]`, with
//! the program at `m_BlobIndex` (a Unity header, then a DXBC container) and its per-variant
//! parameters at `m_ParameterBlobIndices[tier][i]` (see [`super::params`]).

use crate::object::Value;
use std::io;

/// `ShaderCompilerPlatform` D3D11.
pub const PLATFORM_D3D11: i64 = 4;

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn ints(v: Option<&Value<'_>>) -> Vec<i64> {
    v.and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_i64)
        .collect()
}

/// The decompressed blob segments of one platform.
pub struct Blob {
    segments: Vec<Vec<u8>>,
}

impl Blob {
    /// Decompresses the D3D11 segments of a fully read Shader object.
    pub fn d3d11(full: &Value<'_>) -> io::Result<Self> {
        let blob = full
            .get("compressedBlob")
            .and_then(Value::as_bytes)
            .ok_or_else(|| bad("no compressedBlob"))?;
        let p = ints(full.get("platforms"))
            .iter()
            .position(|&x| x == PLATFORM_D3D11)
            .ok_or_else(|| bad("no D3D11 programs"))?;
        let row = |k: &str| ints(full.get(k).and_then(Value::as_array).and_then(|a| a.get(p)));
        let (offs, clens, dlens) = (
            row("offsets"),
            row("compressedLengths"),
            row("decompressedLengths"),
        );
        let mut segments = Vec::with_capacity(offs.len());
        for ((&o, &c), &d) in offs.iter().zip(&clens).zip(&dlens) {
            let src = blob
                .get(o as usize..(o + c) as usize)
                .ok_or_else(|| bad("segment past the blob"))?;
            segments.push(
                lz4_flex::block::decompress(src, d as usize)
                    .map_err(|e| bad(format!("segment: {e}")))?,
            );
        }
        Ok(Self { segments })
    }

    /// The bytes of blob `index`.
    pub fn entry(&self, index: usize) -> Option<&[u8]> {
        let t = self.segments.first()?;
        let u = |at: usize| {
            t.get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        };
        if index >= u(0)? {
            return None;
        }
        let e = 4 + index * 12;
        let (off, len, seg) = (u(e)?, u(e + 4)?, u(e + 8)?);
        self.segments.get(seg)?.get(off..off + len)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Vertex,
    Fragment,
    Hull,
    Domain,
    Geometry,
}

impl Stage {
    pub fn field(self) -> &'static str {
        match self {
            Stage::Vertex => "progVertex",
            Stage::Fragment => "progFragment",
            Stage::Hull => "progHull",
            Stage::Domain => "progDomain",
            Stage::Geometry => "progGeometry",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Stage::Vertex => "vs",
            Stage::Fragment => "ps",
            Stage::Hull => "hs",
            Stage::Domain => "ds",
            Stage::Geometry => "gs",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubProgram {
    pub blob: usize,
    pub params_blob: Option<usize>,
    /// Unity `ShaderGpuProgramType` (18 = DX11 vertex SM5, 19 = pixel SM5, ...).
    pub gpu_program_type: i64,
    pub requirements: i64,
    /// Keyword names, in the order Unity stored them.
    pub keywords: Vec<String>,
}

/// The pass value `m_ParsedForm.m_SubShaders[sub].m_Passes[pass]`.
pub fn pass_value<'v, 'a>(full: &'v Value<'a>, sub: usize, pass: usize) -> Option<&'v Value<'a>> {
    full.path("m_ParsedForm.m_SubShaders")?
        .as_array()?
        .get(sub)?
        .get("m_Passes")?
        .as_array()?
        .get(pass)
}

/// A stage's variants from the last non-empty tier: tiers repeat the same variants and the
/// last one is what D3D11 PCs use.
pub fn sub_programs(full: &Value<'_>, sub: usize, pass: usize, stage: Stage) -> Vec<SubProgram> {
    let names = full
        .path("m_ParsedForm.m_KeywordNames")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let Some(prog) = pass_value(full, sub, pass).and_then(|p| p.get(stage.field())) else {
        return Vec::new();
    };
    let tiers = prog
        .get("m_PlayerSubPrograms")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let Some(t) = tiers
        .iter()
        .rposition(|t| t.as_array().is_some_and(|a| !a.is_empty()))
    else {
        return Vec::new();
    };
    let params = prog
        .get("m_ParameterBlobIndices")
        .and_then(Value::as_array)
        .and_then(|a| a.get(t))
        .map(|r| ints(Some(r)))
        .unwrap_or_default();
    tiers[t]
        .as_array()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            Some(SubProgram {
                blob: e.get("m_BlobIndex")?.as_i64()? as usize,
                params_blob: params.get(i).map(|&b| b as usize),
                gpu_program_type: e.get("m_GpuProgramType").and_then(Value::as_i64)?,
                requirements: e
                    .get("m_ShaderRequirements")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                keywords: ints(e.get("m_KeywordIndices"))
                    .iter()
                    .filter_map(|&k| names.get(k as usize).and_then(Value::as_str))
                    .map(str::to_string)
                    .collect(),
            })
        })
        .collect()
}
