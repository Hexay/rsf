//! Unity sampler states as wgpu samplers.

/// Bit 8 of a Unity inline sampler id: a comparison sampler.
const INLINE_COMPARE_BIT: i64 = 1 << 8;

/// Unity sampler state: filter 0 point / 1 bilinear / 2 trilinear; wrap 0 repeat / 1 clamp /
/// 2 mirror / 3 mirror once, per axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SamplerSpec {
    pub filter: u8,
    pub wrap: [u8; 3],
    pub compare: bool,
}

impl SamplerSpec {
    pub const LINEAR_CLAMP: Self = Self {
        filter: 1,
        wrap: [1; 3],
        compare: false,
    };
    pub const POINT_CLAMP: Self = Self {
        filter: 0,
        wrap: [1; 3],
        compare: false,
    };

    /// A texture's own `m_TextureSettings` filter mode and wrap modes.
    pub fn unity(filter_mode: i32, wrap: [i32; 3]) -> Self {
        Self {
            filter: (filter_mode & 3) as u8,
            wrap: wrap.map(|w| (w & 3) as u8),
            compare: false,
        }
    }

    /// Unity's packed inline sampler id: filter in bits 0-1, U/V/W wrap in bits 2-7.
    pub fn inline(id: i64) -> Self {
        let bits = |at: u32| ((id >> at) & 3) as u8;
        Self {
            filter: bits(0),
            wrap: [bits(2), bits(4), bits(6)],
            compare: id & INLINE_COMPARE_BIT != 0,
        }
    }

    pub fn create(&self, device: &wgpu::Device) -> wgpu::Sampler {
        let wrap = |w: u8| match w {
            0 => wgpu::AddressMode::Repeat,
            2 => wgpu::AddressMode::MirrorRepeat,
            _ => wgpu::AddressMode::ClampToEdge,
        };
        let linear = if self.filter == 0 { wgpu::FilterMode::Nearest } else { wgpu::FilterMode::Linear };
        device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wrap(self.wrap[0]),
            address_mode_v: wrap(self.wrap[1]),
            address_mode_w: wrap(self.wrap[2]),
            mag_filter: linear,
            min_filter: linear,
            mipmap_filter: if self.filter == 2 {
                wgpu::MipmapFilterMode::Linear
            } else {
                wgpu::MipmapFilterMode::Nearest
            },
            compare: self.compare.then_some(wgpu::CompareFunction::GreaterEqual),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_ids_decode_to_unity_states() {
        assert_eq!(SamplerSpec::inline(84), SamplerSpec::POINT_CLAMP);
        assert_eq!(SamplerSpec::inline(85), SamplerSpec::LINEAR_CLAMP);
        assert!(SamplerSpec::inline(85 | 256).compare);
        assert_eq!(SamplerSpec::unity(1, [1, 1, 1]), SamplerSpec::LINEAR_CLAMP);
    }
}
