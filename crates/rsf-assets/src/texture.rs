//! Texture2D and Texture2DArray headers, read through the type tree.

use crate::object::Value;
use crate::reader::bad;
use crate::unityfs::Bundle;
use std::borrow::Cow;
use std::io;

/// Unity `TextureFormat` (the ids in `from_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Alpha8,
    Argb4444,
    Rgb24,
    Rgba32,
    Argb32,
    Rgb565,
    R16,
    Dxt1,
    Dxt5,
    Rgba4444,
    Bgra32,
    RHalf,
    RgHalf,
    RgbaHalf,
    RFloat,
    RgFloat,
    RgbaFloat,
    Bc6h,
    Bc7,
    Bc4,
    Bc5,
    /// Crunch layer over the block format; see `crunch`.
    Dxt1Crunched,
    Dxt5Crunched,
    Rg16,
    R8,
    EtcRgb4Crunched,
    Etc2Rgba8Crunched,
    Other(i32),
}

impl Format {
    pub fn from_id(id: i32) -> Self {
        match id {
            1 => Format::Alpha8,
            2 => Format::Argb4444,
            3 => Format::Rgb24,
            4 => Format::Rgba32,
            5 => Format::Argb32,
            7 => Format::Rgb565,
            9 => Format::R16,
            10 => Format::Dxt1,
            12 => Format::Dxt5,
            13 => Format::Rgba4444,
            14 => Format::Bgra32,
            15 => Format::RHalf,
            16 => Format::RgHalf,
            17 => Format::RgbaHalf,
            18 => Format::RFloat,
            19 => Format::RgFloat,
            20 => Format::RgbaFloat,
            24 => Format::Bc6h,
            25 => Format::Bc7,
            26 => Format::Bc4,
            27 => Format::Bc5,
            28 => Format::Dxt1Crunched,
            29 => Format::Dxt5Crunched,
            62 => Format::Rg16,
            63 => Format::R8,
            64 => Format::EtcRgb4Crunched,
            65 => Format::Etc2Rgba8Crunched,
            other => Format::Other(other),
        }
    }

    pub fn is_crunched(self) -> bool {
        matches!(
            self,
            Format::Dxt1Crunched
                | Format::Dxt5Crunched
                | Format::EtcRgb4Crunched
                | Format::Etc2Rgba8Crunched
        )
    }

    pub fn label(self) -> String {
        match self {
            Format::Other(id) => format!("format{id}"),
            other => format!("{other:?}"),
        }
    }
}

#[derive(Debug)]
pub struct Texture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Slice count; 1 for a plain Texture2D.
    pub depth: u32,
    pub format: Format,
    pub mip_count: u32,
    /// Empty when the pixels are inline in `image data`.
    pub stream_path: String,
    pub stream_offset: u64,
    pub stream_size: u32,
}

impl Texture {
    /// A Texture2D or Texture2DArray. Arrays store a GraphicsFormat in `m_Format`, which
    /// `Format::from_id` does not map correctly; don't trust `format` for arrays.
    pub fn from_value(v: &Value<'_>) -> io::Result<Texture> {
        let int = |k: &str| v.get(k).and_then(Value::as_i64);
        Ok(Texture {
            name: v
                .get("m_Name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            width: int("m_Width").ok_or_else(|| bad("no m_Width"))? as u32,
            height: int("m_Height").ok_or_else(|| bad("no m_Height"))? as u32,
            depth: int("m_Depth").unwrap_or(1).max(1) as u32,
            format: Format::from_id(
                int("m_TextureFormat")
                    .or_else(|| int("m_Format"))
                    .unwrap_or(0) as i32,
            ),
            mip_count: int("m_MipCount").unwrap_or(1) as u32,
            stream_path: v
                .path("m_StreamData.path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            stream_offset: v
                .path("m_StreamData.offset")
                .and_then(Value::as_i64)
                .unwrap_or(0) as u64,
            stream_size: v
                .path("m_StreamData.size")
                .and_then(Value::as_i64)
                .unwrap_or(0) as u32,
        })
    }

    /// The whole mip chain: inline `image data` from `v`, or the streamed range in `bundle`.
    pub fn pixels<'a, B: AsRef<[u8]>>(
        &self,
        bundle: &'a Bundle<B>,
        v: &Value<'a>,
    ) -> io::Result<Cow<'a, [u8]>> {
        if self.stream_path.is_empty() {
            let data = v.get("image data").and_then(Value::as_bytes);
            return data
                .map(Cow::Borrowed)
                .ok_or_else(|| bad("no inline image data"));
        }
        bundle.stream_bytes(
            &self.stream_path,
            self.stream_offset,
            self.stream_size as u64,
        )
    }
}
