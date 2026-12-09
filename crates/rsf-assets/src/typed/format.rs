//! `VertexFormat`: how one vertex component is stored.

pub fn half_to_f32(h: u16) -> f32 {
    let sign = (h as u32 & 0x8000) << 16;
    let exponent = (h >> 10) & 0x1f;
    let mantissa = h as u32 & 0x3ff;
    let bits = match exponent {
        0 if mantissa == 0 => sign,
        // Subnormal half: shift the top set bit into the implicit-one position.
        0 => {
            let shift = mantissa.leading_zeros() - 21;
            sign | ((113 - shift) << 23) | ((mantissa << (shift + 13)) & 0x7f_ffff)
        }
        0x1f => sign | 0x7f80_0000 | (mantissa << 13),
        e => sign | ((e as u32 + 127 - 15) << 23) | (mantissa << 13),
    };
    f32::from_bits(bits)
}

/// Unity `VertexFormat` (2019.1+ numbering).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexFormat {
    Float32,
    Float16,
    UNorm8,
    SNorm8,
    UNorm16,
    SNorm16,
    UInt8,
    SInt8,
    UInt16,
    SInt16,
    UInt32,
    SInt32,
}

impl VertexFormat {
    pub const ALL: [VertexFormat; 12] = [
        Self::Float32,
        Self::Float16,
        Self::UNorm8,
        Self::SNorm8,
        Self::UNorm16,
        Self::SNorm16,
        Self::UInt8,
        Self::SInt8,
        Self::UInt16,
        Self::SInt16,
        Self::UInt32,
        Self::SInt32,
    ];

    pub fn from_u8(id: u8) -> Option<Self> {
        Self::ALL.get(id as usize).copied()
    }

    pub fn size(self) -> usize {
        match self {
            Self::Float32 | Self::UInt32 | Self::SInt32 => 4,
            Self::Float16 | Self::UNorm16 | Self::SNorm16 | Self::UInt16 | Self::SInt16 => 2,
            Self::UNorm8 | Self::SNorm8 | Self::UInt8 | Self::SInt8 => 1,
        }
    }

    pub fn is_integer(self) -> bool {
        matches!(
            self,
            Self::UInt8 | Self::SInt8 | Self::UInt16 | Self::SInt16 | Self::UInt32 | Self::SInt32
        )
    }

    /// One component as a float: normalized formats map to [0,1] / [-1,1], integer formats
    /// convert their value. `b` must hold at least `size()` bytes.
    pub fn read_f32(self, b: &[u8]) -> f32 {
        let u16_at = || u16::from_le_bytes([b[0], b[1]]);
        let u32_at = || u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        match self {
            Self::Float32 => f32::from_bits(u32_at()),
            Self::Float16 => half_to_f32(u16_at()),
            Self::UNorm8 => b[0] as f32 / 255.0,
            // Both -128 and -127 map to -1, as in D3D/Vulkan SNORM.
            Self::SNorm8 => (b[0] as i8 as f32 / 127.0).max(-1.0),
            Self::UNorm16 => u16_at() as f32 / 65535.0,
            Self::SNorm16 => (u16_at() as i16 as f32 / 32767.0).max(-1.0),
            Self::UInt8 => b[0] as f32,
            Self::SInt8 => b[0] as i8 as f32,
            Self::UInt16 => u16_at() as f32,
            Self::SInt16 => u16_at() as i16 as f32,
            Self::UInt32 => u32_at() as f32,
            Self::SInt32 => u32_at() as i32 as f32,
        }
    }

    /// One component as an integer (bone indices): integer formats exactly, signed ones
    /// sign-extended then reinterpreted; float and normalized formats truncate their float value.
    pub fn read_u32(self, b: &[u8]) -> u32 {
        match self {
            Self::UInt8 => b[0] as u32,
            Self::SInt8 => b[0] as i8 as i32 as u32,
            Self::UInt16 => u16::from_le_bytes([b[0], b[1]]) as u32,
            Self::SInt16 => i16::from_le_bytes([b[0], b[1]]) as i32 as u32,
            Self::UInt32 | Self::SInt32 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            _ => self.read_f32(b) as u32, // as-ok: texture decode, not C#
        }
    }
}
