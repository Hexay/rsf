//! Fills [`RustSurface`] (uniform + textures) from a [`Surface`]. Flag bits mirror
//! `assets/shaders/rust_surface_bindings.wesl`.

use super::gpu::{Img, RustSurface, RustSurfaceUniform};
use super::standard::srgb_to_linear;
use super::surface::{Alpha, Channel, Surface, Tex, VertexApply, Workflow};
use bevy::math::Vec4;

mod flag {
    pub const NORMAL_MAP: u32 = 1;
    pub const MASK_MAP: u32 = 1 << 1;
    pub const SPECULAR: u32 = 1 << 2;
    pub const OCCLUSION_MAP: u32 = 1 << 3;
    pub const OCCLUSION_UV1: u32 = 1 << 4;
    pub const DETAIL: u32 = 1 << 5;
    pub const DETAIL_ALBEDO: u32 = 1 << 6;
    pub const DETAIL_NORMAL: u32 = 1 << 7;
    pub const DETAIL_MASK: u32 = 1 << 8;
    pub const DETAIL_LERP: u32 = 1 << 9;
    pub const DETAIL_UV1: u32 = 1 << 10;
    pub const DETAIL_OCCLUSION: u32 = 1 << 12;
    pub const PREMULTIPLY: u32 = 1 << 13;
    pub const EMISSION: u32 = 1 << 14;
    pub const EMISSION_MAP: u32 = 1 << 15;
    /// Shifted left by the layer index (0..3).
    pub const LAYER_ALBEDO: u32 = 1 << 16;
    pub const LAYER_NORMAL: u32 = 1 << 19;
    pub const LAYER_MASK: u32 = 1 << 22;
    pub const LAYER_HEIGHT: u32 = 1 << 25;
    pub const EMISSION_MASK: u32 = 1 << 28;
    pub const EMISSION_UV1: u32 = 1 << 29;
    pub const EMISSION_FRESNEL: u32 = 1 << 30;
    pub const EMISSION_FRESNEL_INVERT: u32 = 1 << 31;
    /// `flags2` bits.
    pub const FOLIAGE: u32 = 1;
    pub const TRANSLUCENCY_MAP: u32 = 1 << 1;
}

fn linear([r, g, b, a]: [f32; 4]) -> Vec4 {
    Vec4::new(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a)
}

fn st(t: Option<Tex>) -> Vec4 {
    Vec4::from_array(t.map_or([1.0, 1.0, 0.0, 0.0], |t| t.st))
}

fn vertex_mode(v: VertexApply) -> (u32, f32) {
    match v {
        VertexApply::Off => (0, 0.0),
        VertexApply::Albedo(s) => (1, s),
        VertexApply::Occlusion(s) => (2, s),
    }
}

fn bits(pairs: &[(bool, u32)]) -> u32 {
    pairs
        .iter()
        .filter(|(on, _)| *on)
        .fold(0, |acc, (_, b)| acc | b)
}

pub fn extension(s: &Surface, img: &dyn Fn(Option<usize>) -> Img) -> RustSurface {
    let tex = |t: Option<Tex>| img(t.map(|t| t.image));
    let mut u = RustSurfaceUniform {
        flags: bits(&[
            (s.normal.is_some(), flag::NORMAL_MAP),
            (s.mask.is_some(), flag::MASK_MAP),
            (s.occlusion.is_some(), flag::OCCLUSION_MAP),
            (s.occlusion_uv1, flag::OCCLUSION_UV1),
            (s.alpha == Alpha::Premultiplied, flag::PREMULTIPLY),
            (s.emission.is_some(), flag::EMISSION),
            (s.emission_map.is_some(), flag::EMISSION_MAP),
            (s.emission_mask.is_some(), flag::EMISSION_MASK),
            (s.emission_uv1, flag::EMISSION_UV1),
            (s.emission_fresnel.is_some(), flag::EMISSION_FRESNEL),
            (
                s.emission_fresnel.is_some_and(|(_, inv)| inv),
                flag::EMISSION_FRESNEL_INVERT,
            ),
        ]),
        normal_scale: s.normal_scale,
        occlusion_strength: s.occlusion_strength,
        ..Default::default()
    };
    match s.workflow {
        Workflow::Metallic {
            metallic,
            smoothness,
        } => (u.metallic, u.smoothness) = (metallic, smoothness),
        Workflow::Specular { color, smoothness } => {
            u.flags |= flag::SPECULAR;
            u.spec_color = linear([color[0], color[1], color[2], 1.0]);
            u.smoothness = smoothness;
        }
    }
    let (vcm, vcs) = vertex_mode(s.vertex_color);
    let (vam, vas) = vertex_mode(s.vertex_alpha);
    (u.vertex_color_mode, u.vertex_alpha_mode) = (vcm, vam);
    u.misc = Vec4::new(vcs, vas, s.env_occlusion, s.horizon_fade);
    let [er, eg, eb] = s.emission.unwrap_or([0.0; 3]);
    let fresnel_power = s.emission_fresnel.map_or(1.0, |(p, _)| p);
    u.emission = Vec4::new(er, eg, eb, fresnel_power);
    u.emission_st = st(s.emission_map);
    u.emission_mask_st = st(s.emission_mask);
    let mut ext = RustSurface {
        normal_map: img(s.normal),
        mask_map: img(s.mask),
        occlusion_map: img(s.occlusion),
        emission_map: tex(s.emission_map),
        emission_mask: tex(s.emission_mask),
        ..Default::default()
    };
    if let Some(d) = &s.detail {
        u.flags |= flag::DETAIL
            | bits(&[
                (d.albedo.is_some(), flag::DETAIL_ALBEDO),
                (d.normal.is_some(), flag::DETAIL_NORMAL),
                (d.mask.is_some(), flag::DETAIL_MASK),
                (d.lerp, flag::DETAIL_LERP),
                (d.uv1, flag::DETAIL_UV1),
                (d.occlusion.is_some(), flag::DETAIL_OCCLUSION),
            ]);
        u.detail_color = linear(d.color);
        u.detail_st = Vec4::from_array(d.st);
        u.detail_params = Vec4::new(
            d.normal_scale,
            d.overlay_metallic,
            d.overlay_smoothness,
            d.occlusion_strength,
        );
        u.detail_blend_flags = d.blend_flags;
        ext.detail_albedo = tex(d.albedo);
        ext.detail_normal = tex(d.normal);
        ext.detail_mask = img(d.mask);
        ext.detail_occlusion = img(d.occlusion);
    }
    if let Some(f) = &s.foliage {
        u.flags2 = flag::FOLIAGE | bits(&[(f.map.is_some(), flag::TRANSLUCENCY_MAP)]);
        let [r, g, b] = f.translucency;
        u.translucency = Vec4::new(r, g, b, f.transmission_scale);
        ext.translucency_map = img(f.map);
    }
    u.layer_count = s.layers.len().min(3) as u32;
    let mut slots = [
        [
            &mut ext.layer_albedo_0,
            &mut ext.layer_normal_0,
            &mut ext.layer_mask_0,
            &mut ext.layer_height_0,
        ],
        [
            &mut ext.layer_albedo_1,
            &mut ext.layer_normal_1,
            &mut ext.layer_mask_1,
            &mut ext.layer_height_1,
        ],
        [
            &mut ext.layer_albedo_2,
            &mut ext.layer_normal_2,
            &mut ext.layer_mask_2,
            &mut ext.layer_height_2,
        ],
    ];
    for (i, (l, slot)) in s.layers.iter().zip(slots.iter_mut()).enumerate() {
        let maps = [l.albedo, l.normal, l.metal_gloss, l.height];
        let layer_bits = [
            flag::LAYER_ALBEDO,
            flag::LAYER_NORMAL,
            flag::LAYER_MASK,
            flag::LAYER_HEIGHT,
        ];
        for ((map, bit), out) in maps.iter().zip(layer_bits).zip(slot.iter_mut()) {
            if map.is_some() {
                u.flags |= bit << i;
            }
            **out = tex(*map);
        }
        let [r, g, b, _] = l.color;
        u.layer_color[i] = linear([r, g, b, l.weight_scale]);
        u.layer_st[i] = Vec4::from_array(l.st);
        u.layer_height_st[i] = st(l.height);
        u.layer_params[i] = Vec4::new(l.metallic, l.smoothness, l.normal_scale, l.factor);
        let channel = match l.channel {
            Channel::R => 0.0,
            Channel::G => 1.0,
            Channel::B => 2.0,
            Channel::A => 3.0,
        };
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        u.layer_params2[i] = Vec4::new(l.falloff, flag(l.invert), channel, l.uv_set as f32);
        u.layer_params3[i] = Vec4::new(
            flag(l.tint_mask),
            l.mask_uv_set as f32,
            flag(l.add_low_freq),
            l.occlusion_override,
        );
    }
    ext.params = u;
    ext
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::surface::{Detail, Family, Layer};

    #[test]
    fn flags_follow_the_surface() {
        let mut s = Surface::new(Family::Standard);
        s.normal = Some(0);
        s.alpha = Alpha::Premultiplied;
        s.workflow = Workflow::Specular {
            color: [0.2; 3],
            smoothness: 0.4,
        };
        s.detail = Some(Detail {
            albedo: None,
            st: [2.0, 2.0, 0.0, 0.0],
            normal: None,
            normal_scale: 1.0,
            mask: Some(1),
            color: [1.0; 4],
            lerp: true,
            blend_flags: -1i32 as u32,
            uv1: false,
            overlay_metallic: 0.0,
            overlay_smoothness: 0.0,
            occlusion: None,
            occlusion_strength: 1.0,
        });
        let e = extension(&s, &|_| None);
        assert_eq!(e.params.detail_st.to_array(), [2.0, 2.0, 0.0, 0.0]);
        assert_eq!(e.params.detail_blend_flags, u32::MAX);
        assert_eq!(e.params.flags2, 0);
        let f = e.params.flags;
        for bit in [
            flag::NORMAL_MAP,
            flag::PREMULTIPLY,
            flag::SPECULAR,
            flag::DETAIL,
            flag::DETAIL_MASK,
            flag::DETAIL_LERP,
        ] {
            assert_ne!(f & bit, 0, "bit {bit:#x}");
        }
        assert_eq!(
            f & (flag::MASK_MAP | flag::EMISSION | flag::DETAIL_ALBEDO),
            0
        );
        assert!((e.params.spec_color.x - srgb_to_linear(0.2)).abs() < 1e-6);
        assert_eq!(e.params.smoothness, 0.4);
    }

    #[test]
    fn layers_carry_uv_sets_weight_scale_and_family_terms() {
        let mut s = Surface::new(Family::BlendLayer);
        s.layers.push(Layer {
            albedo: None,
            st: [3.0, 3.0, 0.5, 0.0],
            color: [1.0, 1.0, 1.0, 0.25],
            tint_mask: true,
            normal: None,
            normal_scale: 1.0,
            metal_gloss: None,
            metallic: 0.0,
            smoothness: 0.5,
            height: Some(Tex {
                image: 4,
                st: [2.0; 4],
            }),
            invert: false,
            factor: 1.0,
            falloff: 2.0,
            channel: Channel::A,
            weight_scale: 0.25,
            uv_set: 2,
            mask_uv_set: 3,
            add_low_freq: true,
            occlusion_override: 0.7,
        });
        let e = extension(&s, &|_| None);
        let p = &e.params;
        assert_eq!(p.layer_count, 1);
        assert_ne!(p.flags & flag::LAYER_HEIGHT, 0);
        assert_eq!(p.layer_st[0].to_array(), [3.0, 3.0, 0.5, 0.0]);
        assert_eq!(p.layer_color[0].w, 0.25);
        assert_eq!(p.layer_params2[0].to_array(), [2.0, 0.0, 3.0, 2.0]);
        assert_eq!(p.layer_params3[0].to_array(), [1.0, 3.0, 1.0, 0.7]);
    }
}
