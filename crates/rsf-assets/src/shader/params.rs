//! Per-variant constant-buffer layouts and resource bind slots, rebuilt from the Shader object
//! because Unity strips DXBC reflection (no RDEF). A stage's `m_CommonParameters` holds what all
//! its variants share (names are indices into the pass's `m_NameIndices`); each variant adds its
//! own from a blob (`super::blob_params`, names inline). [`variant`] merges the two.

use super::blob_params;
use super::program::{Blob, Stage, SubProgram, pass_value};
use crate::object::Value;
use std::collections::BTreeMap;
use std::io;

/// `ShaderParamType` of a vector/matrix field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamType {
    Float,
    Int,
    Bool,
    Half,
    Short,
    UInt,
    Other(i64),
}

impl ParamType {
    pub(crate) fn from_i64(v: i64) -> Self {
        match v {
            0 => Self::Float,
            1 => Self::Int,
            2 => Self::Bool,
            3 => Self::Half,
            4 => Self::Short,
            5 => Self::UInt,
            n => Self::Other(n),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    /// Byte offset in the buffer.
    pub offset: u32,
    /// Matrices have `rows > 1`; vectors are 1 x `cols`.
    pub rows: u32,
    pub cols: u32,
    /// 0 for a single value.
    pub array: u32,
    pub ty: ParamType,
}

impl Field {
    /// Bytes the field spans: HLSL packing, every array element and matrix row but the last
    /// padded to 16.
    pub fn span(&self) -> u32 {
        let one = 16 * (self.rows - 1) + 4 * self.cols;
        match self.array {
            0 | 1 => one,
            n => 16 * self.rows * (n - 1) + one,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CBuffer {
    pub name: String,
    /// `b` register, -1 when the variant does not bind the buffer.
    pub slot: i32,
    pub size: u32,
    pub fields: Vec<Field>,
}

impl CBuffer {
    /// The field covering byte `offset`, if any.
    pub fn field_at(&self, offset: u32) -> Option<&Field> {
        self.fields
            .iter()
            .find(|f| (f.offset..f.offset + f.span()).contains(&offset))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextureSlot {
    pub name: String,
    pub slot: i32,
    /// The `s` register Unity pairs with it; -1 when it borrows another texture's sampler.
    pub sampler: i32,
    /// `TextureDimension`: 2 = 2D, 3 = 3D, 4 = cube, 5 = 2D array.
    pub dim: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    pub cbuffers: Vec<CBuffer>,
    pub textures: Vec<TextureSlot>,
    /// `(sampler, s register)` of Unity's inline sampler states (common parameters only).
    pub samplers: Vec<(i64, i32)>,
    /// `(name, t register)` of structured/raw buffers.
    pub buffers: Vec<(String, i32)>,
}

impl Layout {
    pub fn cbuffer(&self, name: &str) -> Option<&CBuffer> {
        self.cbuffers.iter().find(|c| c.name == name)
    }

    pub fn cbuffer_at(&self, slot: i32) -> Option<&CBuffer> {
        self.cbuffers.iter().find(|c| c.slot == slot)
    }

    /// Adds `other`'s buffers, fields, textures and samplers that this layout lacks.
    pub fn merge(&mut self, other: &Layout) {
        for cb in &other.cbuffers {
            match self.cbuffers.iter_mut().find(|c| c.name == cb.name) {
                Some(c) => {
                    c.size = c.size.max(cb.size);
                    if c.slot < 0 {
                        c.slot = cb.slot;
                    }
                    for f in &cb.fields {
                        if !c.fields.iter().any(|g| g.name == f.name) {
                            c.fields.push(f.clone());
                        }
                    }
                    c.fields.sort_by_key(|f| f.offset);
                }
                None => self.cbuffers.push(cb.clone()),
            }
        }
        for t in &other.textures {
            if !self.textures.iter().any(|x| x.name == t.name) {
                self.textures.push(t.clone());
            }
        }
        for s in &other.samplers {
            if !self.samplers.contains(s) {
                self.samplers.push(*s);
            }
        }
        for b in &other.buffers {
            if !self.buffers.contains(b) {
                self.buffers.push(b.clone());
            }
        }
        self.cbuffers.sort_by_key(|c| (c.slot < 0, c.slot));
        self.textures.sort_by_key(|t| t.slot);
        self.samplers.sort_by_key(|s| s.1);
    }
}

/// `m_NameIndices` inverted: index -> name.
pub fn name_table(pass: &Value<'_>) -> BTreeMap<i64, String> {
    match pass.get("m_NameIndices") {
        Some(Value::Map(m)) => m
            .iter()
            .filter_map(|(k, v)| Some((v.as_i64()?, k.clone())))
            .collect(),
        _ => BTreeMap::new(),
    }
}

fn int(v: &Value<'_>, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(-1)
}

fn list<'v, 'a>(v: &'v Value<'a>, k: &str) -> &'v [Value<'a>] {
    v.get(k).and_then(Value::as_array).unwrap_or_default()
}

/// A stage's `m_CommonParameters` as a layout.
pub fn common(p: &Value<'_>, names: &BTreeMap<i64, String>) -> Layout {
    let name = |i: i64| names.get(&i).cloned().unwrap_or_else(|| format!("#{i}"));
    let field = |v: &Value<'_>, rows: u32, cols: u32| Field {
        name: name(int(v, "m_NameIndex")),
        offset: int(v, "m_Index") as u32,
        rows,
        cols,
        array: int(v, "m_ArraySize").max(0) as u32,
        ty: ParamType::from_i64(int(v, "m_Type")),
    };
    let bindings: BTreeMap<i64, i64> = list(p, "m_ConstantBufferBindings")
        .iter()
        .map(|b| (int(b, "m_NameIndex"), int(b, "m_Index")))
        .collect();
    let mut out = Layout::default();
    for cb in list(p, "m_ConstantBuffers") {
        let mut fields: Vec<Field> = list(cb, "m_VectorParams")
            .iter()
            .map(|v| field(v, 1, int(v, "m_Dim") as u32))
            .chain(list(cb, "m_MatrixParams").iter().map(|m| {
                let cols = match int(m, "m_ColumnCount") {
                    c @ 1..=4 => c as u32,
                    _ => 4,
                };
                field(m, int(m, "m_RowCount") as u32, cols)
            }))
            .collect();
        fields.sort_by_key(|f| f.offset);
        let n = int(cb, "m_NameIndex");
        out.cbuffers.push(CBuffer {
            name: name(n),
            slot: bindings.get(&n).copied().unwrap_or(-1) as i32,
            size: int(cb, "m_Size") as u32,
            fields,
        });
    }
    // Bindings of buffers whose fields all live in the variants' blobs.
    for (n, slot) in &bindings {
        if !out.cbuffers.iter().any(|c| c.name == name(*n)) {
            out.cbuffers.push(CBuffer {
                name: name(*n),
                slot: *slot as i32,
                size: 0,
                fields: Vec::new(),
            });
        }
    }
    out.textures = list(p, "m_TextureParams")
        .iter()
        .map(|t| TextureSlot {
            name: name(int(t, "m_NameIndex")),
            slot: int(t, "m_Index") as i32,
            sampler: int(t, "m_SamplerIndex") as i32,
            dim: int(t, "m_Dim") as i32,
        })
        .collect();
    out.samplers = list(p, "m_Samplers")
        .iter()
        .map(|s| (int(s, "sampler"), int(s, "bindPoint") as i32))
        .collect();
    out.buffers = list(p, "m_BufferParams")
        .iter()
        .map(|b| (name(int(b, "m_NameIndex")), int(b, "m_Index") as i32))
        .collect();
    out.merge(&Layout::default());
    out
}

/// The full layout of one variant: the stage's common parameters plus the variant's blob.
pub fn variant(
    full: &Value<'_>,
    sub: usize,
    pass: usize,
    stage: Stage,
    sp: &SubProgram,
    blob: &Blob,
) -> io::Result<Layout> {
    let pv = pass_value(full, sub, pass).ok_or_else(|| io::Error::other("no such pass"))?;
    let names = name_table(pv);
    let mut out = pv
        .get(stage.field())
        .and_then(|p| p.get("m_CommonParameters"))
        .map(|c| common(c, &names))
        .unwrap_or_default();
    if let Some(b) = sp.params_blob {
        let bytes = blob
            .entry(b)
            .ok_or_else(|| io::Error::other(format!("no parameter blob {b}")))?;
        let own = blob_params::parse(bytes)?;
        out.merge(&own.layout);
        out.merge(&Layout {
            buffers: own.buffers.clone(),
            ..Layout::default()
        });
        for (name, slot) in &own.bindings {
            if let Some(c) = out.cbuffers.iter_mut().find(|c| &c.name == name) {
                c.slot = *slot;
            }
        }
        out.merge(&Layout::default());
    }
    Ok(out)
}
