//! Per-stage bindings from a variant's layout: constant buffers from caller-filled bytes,
//! textures from a caller lookup (else Unity's built-in default for the slot), and samplers:
//! a texture's own settings at its paired `s` register, Unity's inline sampler states decoded
//! from their packed id.

use crate::assets::Res;
use crate::d3d::device::Dx;
use crate::d3d::pipeline::StageBind;
use crate::d3d::resources::{constant_buffer, texture_sampler, texture_view};
use crate::d3d::shadowmap::comparison_sampler;
use crate::textures;
use rsf_assets::shader::params::{CBuffer, Layout, TextureSlot};
use rsf_assets::typed::TextureSettings;
use windows::Win32::Graphics::Direct3D11::ID3D11ShaderResourceView;

pub type View = ID3D11ShaderResourceView;

/// Trilinear wrap: scene textures without their own settings.
pub const DEFAULT_SAMPLER: TextureSettings = TextureSettings {
    filter_mode: 2,
    aniso: 1,
    mip_bias: 0.0,
    wrap_u: 0,
    wrap_v: 0,
    wrap_w: 0,
};

/// Bit 8 of an inline sampler id: a comparison sampler (`..._compare`, the shadow atlas).
const COMPARE_BIT: i64 = 1 << 8;

/// Unity's packed inline sampler (`sampler_linear_clamp` etc.): filter in bits 0-1, U/V/W wrap
/// in bits 2-7 (0 repeat, 1 clamp, 2 mirror, 3 mirror once); bit 8 = compare.
pub fn inline_settings(id: i64) -> TextureSettings {
    let bits = |at: u32| ((id >> at) & 3) as i32;
    TextureSettings {
        filter_mode: bits(0),
        aniso: 1,
        mip_bias: 0.0,
        wrap_u: bits(2),
        wrap_v: bits(4),
        wrap_w: bits(6),
    }
}

/// A slot's bound view and its sampler settings; None = Unity's default texture.
pub type TexLookup<'a> = &'a dyn Fn(&TextureSlot) -> Option<(View, Option<TextureSettings>)>;

/// Bindings of one stage. `cb` fills a constant buffer's bytes; `tex` binds textures, else the
/// slot gets Unity's built-in `default_name`.
pub fn stage(
    dx: &Dx,
    layout: &Layout,
    cb: &dyn Fn(&CBuffer) -> Vec<u8>,
    tex: TexLookup<'_>,
    default_name: &dyn Fn(&TextureSlot) -> String,
) -> Res<StageBind> {
    let mut out = StageBind::default();
    for c in layout.cbuffers.iter().filter(|c| c.slot >= 0) {
        out.cb
            .push((c.slot as u32, constant_buffer(&dx.device, &cb(c))?));
    }
    for t in layout.textures.iter().filter(|t| t.slot >= 0) {
        let (view, settings) = match tex(t) {
            Some(x) => x,
            None => {
                let img = textures::builtin(&default_name(t), t.dim);
                (texture_view(&dx.device, &img)?, None)
            }
        };
        out.srv.push((t.slot as u32, view));
        if t.sampler >= 0 {
            let s = settings.unwrap_or(DEFAULT_SAMPLER);
            out.smp
                .push((t.sampler as u32, texture_sampler(&dx.device, &s)?));
        }
    }
    for &(id, reg) in layout.samplers.iter().filter(|s| s.1 >= 0) {
        if out.smp.iter().all(|(r, _)| *r != reg as u32) {
            let s = if id & COMPARE_BIT != 0 {
                comparison_sampler(&dx.device)?
            } else {
                texture_sampler(&dx.device, &inline_settings(id))?
            };
            out.smp.push((reg as u32, s));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_ids_decode_to_unity_states() {
        let point_clamp = inline_settings(84);
        assert_eq!(
            (
                point_clamp.filter_mode,
                point_clamp.wrap_u,
                point_clamp.wrap_v
            ),
            (0, 1, 1)
        );
        let linear_clamp = inline_settings(85);
        assert_eq!((linear_clamp.filter_mode, linear_clamp.wrap_w), (1, 1));
    }
}
