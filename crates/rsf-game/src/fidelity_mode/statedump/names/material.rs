//! A loaded material's uploaded values under the Unity property names its family's mapping read
//! them from (`material::standard`, `material::foliage`). Values are what the GPU gets: colours
//! after our sRGB decode carry `space: linear`; Foliage `_BaseColor` is mapped back from the
//! shader multiplier we upload (`material::base_color_multiplier`) to the serialized colour vanilla
//! uploads. Layer, terrain-layer and
//! secondary-detail lanes have no one vanilla property and keep `rsf:` names.

use crate::material::MaterialInfo;
use crate::material::ext::flag;
use crate::material::gpu::RustMaterial;
use crate::material::surface::Family;
use bevy::asset::Handle;
use bevy::image::Image;
use bevy::math::Vec4;
use bevy::prelude::AlphaMode;
use fidelity::state::{Entry, Material, Props, Texture};

fn v(x: Vec4) -> Entry {
    Entry::vector(x.to_array())
}

fn put(p: &mut Props, k: &str, e: Entry) {
    p.insert(k.to_string(), e);
}

pub fn material(info: &MaterialInfo, m: &RustMaterial, tex: &dyn Fn(&Handle<Image>) -> Option<Texture>) -> Material {
    let foliage = info.family == Family::Foliage;
    let name = |standard: &'static str, foliage_name: &'static str| if foliage { foliage_name } else { standard };
    let (b, u) = (&m.base, &m.extension.params);
    let mut p = Props::new();
    let c = b.base_color.to_linear();
    if foliage {
        // We upload the shader's multiplier, vanilla the serialized [HDR] colour it derives it from.
        let s = |m: f32| crate::material::standard::srgb_to_linear(m);
        put(&mut p, "_BaseColor", Entry::vector([s(c.red), s(c.green), s(c.blue), c.alpha]));
    } else {
        put(&mut p, "_Color", Entry::vector([c.red, c.green, c.blue, c.alpha]).linear());
    }
    let st = b.uv_transform;
    let main_st = [st.matrix2.x_axis.x, st.matrix2.y_axis.y, st.translation.x, st.translation.y];
    put(&mut p, name("_MainTex_ST", "_BaseColorMap_ST"), Entry::vector(main_st));
    if let AlphaMode::Mask(cut) = b.alpha_mode {
        put(&mut p, name("_Cutoff", "_OpacityMaskClip"), Entry::float(cut));
    }
    put(&mut p, name("_BumpScale", "_NormalScale"), Entry::float(u.normal_scale));
    if foliage {
        put(&mut p, "_Roughness", Entry::float(1.0 - u.smoothness));
        // Inverse of foliage::map's reflectance = sqrt(_Specular / 2).
        put(&mut p, "_Specular", Entry::float(2.0 * b.reflectance * b.reflectance));
        put(&mut p, "_VertexOcclusionStrength", Entry::float(u.misc.y));
        let t = u.translucency;
        put(&mut p, "_Translucency", Entry::vector([t.x, t.y, t.z, 1.0]));
    } else {
        standard(&mut p, u, info.emission_raw);
    }
    rsf_lanes(&mut p, u);
    let mask = if u.flags & flag::SPECULAR != 0 { "_SpecGlossMap" } else { "_MetallicGlossMap" };
    let e = &m.extension;
    let slots = [
        (name("_MainTex", "_BaseColorMap"), b.base_color_texture.as_ref()),
        (name("_BumpMap", "_NormalMap"), e.normal_map.as_ref()),
        (mask, e.mask_map.as_ref()),
        ("_OcclusionMap", e.occlusion_map.as_ref()),
        ("_DetailAlbedoMap", e.detail_albedo.as_ref()),
        ("_DetailNormalMap", e.detail_normal.as_ref()),
        ("_DetailMask", e.detail_mask.as_ref()),
        ("_EmissionMap", e.emission_map.as_ref()),
        ("_TranslucencyMap", e.translucency_map.as_ref()),
    ];
    for (k, h) in slots {
        if let Some(h) = h {
            put(&mut p, k, Entry::texture(tex(h)));
        }
    }
    Material {
        name: info.name.clone(),
        shader: info.shader.clone(),
        keywords: info.keywords.clone(),
        queue: Some(info.queue),
        instance: Some(false),
        props: p,
    }
}

/// Rust/Standard and the blend families' base inputs.
fn standard(p: &mut Props, u: &crate::material::gpu::RustSurfaceUniform, emission_raw: bool) {
    put(p, "_Glossiness", Entry::float(u.smoothness));
    if u.flags & flag::SPECULAR != 0 {
        put(p, "_SpecColor", v(u.spec_color).linear());
    } else {
        put(p, "_Metallic", Entry::float(u.metallic));
    }
    put(p, "_OcclusionStrength", Entry::float(u.occlusion_strength));
    if u.vertex_color_mode != 0 {
        put(p, "_ApplyVertexColorStrength", Entry::float(u.misc.x));
    }
    if u.vertex_alpha_mode != 0 {
        put(p, "_ApplyVertexAlphaStrength", Entry::float(u.misc.y));
    }
    put(p, "_EnvReflOcclusionStrength", Entry::float(u.misc.z));
    put(p, "_EnvReflHorizonFade", Entry::float(u.misc.w));
    let em = u.emission;
    if u.flags & flag::EMISSION != 0 {
        let e = Entry::rgb([em.x, em.y, em.z]);
        put(p, "_EmissionColor", if emission_raw { e } else { e.linear() });
    }
    if u.flags & flag::EMISSION_FRESNEL != 0 {
        put(p, "_EmissionFresnelPower", Entry::float(em.w));
    }
    if u.flags & flag::EMISSION_MAP != 0 {
        put(p, "_EmissionMap_ST", v(u.emission_st));
    }
    if u.flags & flag::DETAIL != 0 {
        put(p, "_DetailColor", v(u.detail_color).linear());
        put(p, "_DetailAlbedoMap_ST", v(u.detail_st));
        let d = u.detail_params;
        put(p, "_DetailNormalMapScale", Entry::float(d.x));
        put(p, "_DetailOverlayMetallic", Entry::float(d.y));
        put(p, "_DetailOverlaySmoothness", Entry::float(d.z));
        put(p, "_DetailOcclusionStrength", Entry::float(d.w));
        put(p, "_DetailBlendFlags", Entry::int(i64::from(u.detail_blend_flags as i32)));
    }
}

fn rsf_lanes(p: &mut Props, u: &crate::material::gpu::RustSurfaceUniform) {
    put(p, "rsf:flags", Entry::int(u.flags.into()));
    put(p, "rsf:flags2", Entry::int(u.flags2.into()));
    for i in 0..(u.layer_count as usize).min(3) {
        for (k, x) in [
            ("color", u.layer_color[i]),
            ("st", u.layer_st[i]),
            ("params", u.layer_params[i]),
            ("params2", u.layer_params2[i]),
            ("params3", u.layer_params3[i]),
        ] {
            put(p, &format!("rsf:layer{i}_{k}"), v(x));
        }
    }
    if crate::material::ext::melds_terrain(u) {
        put(p, "rsf:terrain_layer", v(u.terrain_layer));
        put(p, "rsf:terrain_dir", v(u.terrain_dir));
    }
    if u.flags2 & flag::DETAIL != 0 {
        put(p, "rsf:detail2_color", v(u.detail2_color).linear());
        put(p, "rsf:detail2_st", v(u.detail2_st));
        put(p, "rsf:detail2_params", v(u.detail2_params));
    }
}
