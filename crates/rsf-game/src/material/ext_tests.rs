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
        occlusion_alpha: false,
        occlusion_strength: 1.0,
        four_way: None,
    });
    let e = extension(&s, &|_| None);
    assert_eq!(e.params.detail_st.to_array(), [2.0, 2.0, 0.0, 0.0]);
    assert_eq!(e.params.detail_blend_flags, u32::MAX);
    assert_eq!(e.params.detail_weight.to_array(), [1.0, 1.0, 0.0, 0.0]);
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
        f & (flag::MASK_MAP | flag::EMISSION | flag::DETAIL_ALBEDO | flag::DETAIL_MASK_UV),
        0
    );
    assert!((e.params.spec_color.x - srgb_to_linear(0.2)).abs() < 1e-6);
    assert_eq!(e.params.smoothness, 0.4);
}

#[test]
fn four_way_detail_weight_mask_tiling_and_order() {
    use crate::material::surface::FourWayDetail;
    let mut s = Surface::new(Family::Blend4Way);
    s.detail = Some(Detail {
        albedo: None,
        st: [10.0, 10.0, 0.0, 0.0],
        normal: None,
        normal_scale: 1.0,
        mask: Some(1),
        color: [1.0; 4],
        lerp: false,
        blend_flags: 0,
        uv1: false,
        overlay_metallic: 0.0,
        overlay_smoothness: 0.0,
        occlusion: None,
        occlusion_alpha: false,
        occlusion_strength: 1.0,
        four_way: Some(FourWayDetail {
            mask_st: [2.0, 2.0, 0.5, 0.0],
            factor: 3.0,
            falloff: 0.5,
            after_layers: true,
        }),
    });
    let p = extension(&s, &|_| None).params;
    assert_eq!(p.detail_weight.to_array(), [4.0, 0.5, 0.0, 0.0]);
    assert_eq!(p.detail_mask_st.to_array(), [2.0, 2.0, 0.5, 0.0]);
    assert_ne!(p.flags & flag::DETAIL_MASK_UV, 0);
    assert_ne!(p.flags2 & flag::DETAIL_AFTER_LAYERS, 0);
}

#[test]
fn terrain_blend_secondary_detail_and_terrain_layer() {
    use crate::material::surface::{TerrainLayer, TerrainSource};
    let mut s = Surface::new(Family::TerrainBlend);
    let albedo = Some(Tex {
        image: 2,
        st: [1.0; 4],
    });
    s.detail2 = Some(Detail {
        albedo,
        st: [3.0, 3.0, 0.0, 0.0],
        normal: None,
        normal_scale: 2.0,
        mask: None,
        color: [1.0, 1.0, 1.0, 0.5],
        lerp: false,
        blend_flags: 0,
        uv1: true,
        overlay_metallic: 0.0,
        overlay_smoothness: 1.0,
        occlusion: Some(2),
        occlusion_alpha: true,
        occlusion_strength: 1.0,
        four_way: None,
    });
    s.terrain_layer = Some(TerrainLayer {
        source: TerrainSource::Mask,
        factor: 2.0,
        falloff: 3.0,
        by_direction: true,
        direction: [0.0, 1.0, 0.0],
        mask: Some(5),
        mask_st: [1.0, 1.0, 0.0, 0.0],
        mask_uv1: true,
        mask_invert: true,
    });
    let e = extension(&s, &|_| None);
    let p = &e.params;
    assert_eq!(p.flags & flag::DETAIL, 0, "secondary bits stay out of flags");
    for bit in [
        flag::DETAIL,
        flag::DETAIL_ALBEDO,
        flag::DETAIL_UV1,
        flag::DETAIL_OCCLUSION,
        flag::DETAIL2_OCCLUSION_ALPHA,
        flag::TERRAIN_LAYER,
        flag::TERRAIN_MASK_INVERT,
    ] {
        assert_ne!(p.flags2 & bit, 0, "bit {bit:#x}");
    }
    assert_eq!(p.detail2_st.to_array(), [3.0, 3.0, 0.0, 0.0]);
    assert_eq!(p.detail2_params.to_array(), [2.0, 0.0, 1.0, 1.0]);
    assert_eq!(p.terrain_layer.to_array(), [3.0, 3.0, 1.0, 3.0]);
    assert_eq!(p.terrain_dir.to_array(), [0.0, 1.0, 0.0, 1.0]);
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
