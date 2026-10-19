//! Unity's packed vertex buffer: up to 14 attributes spread over streams, each attribute 1-4
//! components of one `VertexFormat`.

use super::format::VertexFormat;
use crate::reader::bad;
use std::io;

/// Unity `VertexAttribute`, in channel order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute {
    Position,
    Normal,
    Tangent,
    Color,
    /// UV0-7.
    TexCoord(u8),
    BlendWeight,
    BlendIndices,
}

impl Attribute {
    pub const COUNT: usize = 14;

    pub fn index(self) -> usize {
        match self {
            Self::Position => 0,
            Self::Normal => 1,
            Self::Tangent => 2,
            Self::Color => 3,
            Self::TexCoord(n) => 4 + n.min(7) as usize,
            Self::BlendWeight => 12,
            Self::BlendIndices => 13,
        }
    }

    pub fn from_index(i: usize) -> Option<Self> {
        Some(match i {
            0 => Self::Position,
            1 => Self::Normal,
            2 => Self::Tangent,
            3 => Self::Color,
            4..=11 => Self::TexCoord(i as u8 - 4),
            12 => Self::BlendWeight,
            13 => Self::BlendIndices,
            _ => return None,
        })
    }
}

/// `ChannelInfo` as serialized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChannelInfo {
    pub stream: u8,
    pub offset: u8,
    pub format: u8,
    /// Low nibble is the component count; the high nibble carries flags.
    pub dimension: u8,
}

impl ChannelInfo {
    pub fn components(&self) -> usize {
        (self.dimension & 0x0f) as usize
    }
}

/// One present attribute, resolved against a vertex count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placed {
    start: usize,
    stride: usize,
    format: VertexFormat,
    components: usize,
}

/// Where every present attribute lives in the vertex buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VertexLayout {
    attributes: [Option<Placed>; Attribute::COUNT],
    vertex_count: usize,
    byte_len: usize,
}

impl VertexLayout {
    /// Streams are packed in order, each starting on a 16-byte boundary; a stream's stride is
    /// the end of its furthest channel. The buffer is not padded after the last stream.
    pub fn new(channels: &[ChannelInfo], vertex_count: u32) -> io::Result<Self> {
        let count = vertex_count as usize;
        let mut strides = [0usize; 256];
        let mut formats = [None; Attribute::COUNT];
        for (i, c) in channels.iter().enumerate().take(Attribute::COUNT) {
            if c.components() == 0 {
                continue;
            }
            let format = VertexFormat::from_u8(c.format)
                .ok_or_else(|| bad(format!("channel {i}: unknown vertex format {}", c.format)))?;
            let end = c.offset as usize + format.size() * c.components();
            let s = &mut strides[c.stream as usize];
            *s = (*s).max(end);
            formats[i] = Some(format);
        }
        let mut stream_start = [0usize; 256];
        let (mut at, mut byte_len) = (0usize, 0usize);
        for (s, &stride) in strides.iter().enumerate() {
            if stride == 0 {
                continue;
            }
            at = at.div_ceil(16) * 16;
            stream_start[s] = at;
            at += stride * count;
            byte_len = at;
        }
        let mut attributes = [None; Attribute::COUNT];
        for (i, slot) in attributes.iter_mut().enumerate() {
            let (Some(format), Some(c)) = (formats[i], channels.get(i)) else {
                continue;
            };
            *slot = Some(Placed {
                start: stream_start[c.stream as usize] + c.offset as usize,
                stride: strides[c.stream as usize],
                format,
                components: c.components(),
            });
        }
        Ok(Self {
            attributes,
            vertex_count: count,
            byte_len,
        })
    }

    pub fn vertex_count(&self) -> usize {
        self.vertex_count
    }

    /// Bytes the layout spans; vertex data must be at least this long.
    pub fn byte_len(&self) -> usize {
        self.byte_len
    }

    pub fn has(&self, attr: Attribute) -> bool {
        self.attributes[attr.index()].is_some()
    }

    /// Checks `data` covers the layout, so every view read is in bounds.
    pub fn bind<'d>(&self, data: &'d [u8]) -> io::Result<Vertices<'d, '_>> {
        if data.len() < self.byte_len {
            return Err(bad(format!(
                "vertex data is {} bytes, layout needs {}",
                data.len(),
                self.byte_len
            )));
        }
        Ok(Vertices { layout: self, data })
    }
}

pub struct Vertices<'d, 'l> {
    layout: &'l VertexLayout,
    data: &'d [u8],
}

impl<'d> Vertices<'d, '_> {
    pub fn attribute(&self, attr: Attribute) -> Option<AttributeView<'d>> {
        let p = self.layout.attributes[attr.index()]?;
        Some(AttributeView {
            data: self.data,
            p,
            count: self.layout.vertex_count,
        })
    }
}

/// A strided view of one attribute. Missing components read as 0.
#[derive(Clone, Copy)]
pub struct AttributeView<'d> {
    data: &'d [u8],
    p: Placed,
    count: usize,
}

impl AttributeView<'_> {
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn format(&self) -> VertexFormat {
        self.p.format
    }
    pub fn components(&self) -> usize {
        self.p.components
    }

    fn component(&self, i: usize, d: usize) -> &[u8] {
        let at = self.p.start + i * self.p.stride + d * self.p.format.size();
        &self.data[at..at + self.p.format.size()]
    }

    pub fn f32<const N: usize>(&self, i: usize) -> [f32; N] {
        std::array::from_fn(|d| {
            if d < self.p.components {
                self.p.format.read_f32(self.component(i, d))
            } else {
                0.0
            }
        })
    }

    pub fn u32<const N: usize>(&self, i: usize) -> [u32; N] {
        std::array::from_fn(|d| {
            if d < self.p.components {
                self.p.format.read_u32(self.component(i, d))
            } else {
                0
            }
        })
    }

    pub fn to_f32<const N: usize>(&self) -> Vec<[f32; N]> {
        (0..self.count).map(|i| self.f32(i)).collect()
    }

    pub fn to_u32<const N: usize>(&self) -> Vec<[u32; N]> {
        (0..self.count).map(|i| self.u32(i)).collect()
    }
}
