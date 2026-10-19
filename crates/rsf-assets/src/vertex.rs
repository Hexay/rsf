//! Unity's packed vertex layout: which attribute sits where in which stream, and how to read
//! one component of any of the 12 vertex formats.

use crate::object::Value;
use crate::reader::bad;
use crate::typed::VertexFormat;
pub use crate::typed::half_to_f32;
use std::io;

/// Unity `VertexAttribute` order; only the decoded ones are named.
pub const CHANNEL_POSITION: usize = 0;
pub const CHANNEL_NORMAL: usize = 1;
pub const CHANNEL_UV0: usize = 4;

#[derive(Clone, Copy)]
pub struct Channel {
    pub stream: usize,
    pub offset: usize,
    pub format: u8,
    pub dimension: usize,
}

impl Channel {
    pub fn size(&self) -> usize {
        format_size(self.format) * self.dimension
    }
}

pub fn format_size(format: u8) -> usize {
    VertexFormat::from_u8(format).map_or(1, VertexFormat::size)
}

pub fn read_channels(v: &Value<'_>) -> io::Result<Vec<Channel>> {
    let list = v
        .path("m_VertexData.m_Channels")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("no m_VertexData.m_Channels"))?;
    Ok(list
        .iter()
        .map(|c| {
            let int = |k: &str| c.get(k).and_then(Value::as_i64).unwrap_or(0);
            Channel {
                stream: int("stream") as usize,
                offset: int("offset") as usize,
                format: int("format") as u8,
                // High nibble carries flags, not a count.
                dimension: (int("dimension") & 0x0f) as usize,
            }
        })
        .collect())
}

/// Bytes per vertex in each stream. A zero-dimension channel is absent.
pub fn stream_strides(channels: &[Channel]) -> Vec<usize> {
    let streams = channels
        .iter()
        .filter(|c| c.dimension > 0)
        .map(|c| c.stream)
        .max()
        .unwrap_or(0);
    (0..=streams)
        .map(|s| {
            channels
                .iter()
                .filter(|c| c.dimension > 0 && c.stream == s)
                .map(|c| c.offset + c.size())
                .max()
                .unwrap_or(0)
        })
        .collect()
}

/// Byte offset of each stream plus a final total. Streams start on 16-byte boundaries, but
/// the buffer is not padded after the last one.
pub fn stream_starts(strides: &[usize], count: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(strides.len() + 1);
    let mut at = 0;
    for stride in strides {
        out.push(at);
        at = (at + stride * count).div_ceil(16) * 16;
    }
    out.push(out.last().copied().unwrap_or(0) + strides.last().copied().unwrap_or(0) * count);
    out
}

/// 0.0 for an unknown format or a read past `data`.
pub fn read_component(data: &[u8], at: usize, format: u8) -> f32 {
    let Some(f) = VertexFormat::from_u8(format) else {
        return 0.0;
    };
    data.get(at..at + f.size()).map_or(0.0, |b| f.read_f32(b))
}
