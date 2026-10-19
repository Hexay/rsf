//! Rebuilds the generic reader's `Value` tree from a typed struct, using the tree's field names,
//! so the two paths can be diffed. Scene classes and Material here; assets in `mirror_assets`.

use rsf_assets::typed::{
    Aabb, GameObject, Material, MeshFilter, MeshRenderer, StreamInfo, TextureSettings, Transform,
};
use rsf_assets::{AssetRef, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;

pub trait Mirror<'a> {
    fn mirror(&self) -> Value<'a>;
}

pub fn map<'a>(fields: Vec<(&str, Value<'a>)>) -> Value<'a> {
    Value::Map(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

pub fn int(v: impl Into<i64>) -> Value<'static> {
    Value::Int(v.into())
}

pub fn float(f: f32) -> Value<'static> {
    Value::Float(f as f64)
}

pub fn text<'a>(s: impl AsRef<str>) -> Value<'a> {
    Value::Str(s.as_ref().to_string())
}

pub fn pptr<'a>(r: &AssetRef) -> Value<'a> {
    Value::Pptr(r.file_id, r.path_id)
}

pub fn array<'a, T>(items: &[T], f: impl Fn(&T) -> Value<'a>) -> Value<'a> {
    Value::Array(items.iter().map(f).collect())
}

/// A float struct with these field names, e.g. `["x", "y", "z"]`.
pub fn floats<'a>(names: &[&str], v: &[f32]) -> Value<'a> {
    map(names.iter().zip(v).map(|(n, f)| (*n, float(*f))).collect())
}

pub const XYZ: [&str; 3] = ["x", "y", "z"];
pub const XYZW: [&str; 4] = ["x", "y", "z", "w"];

pub fn aabb<'a>(a: &Aabb) -> Value<'a> {
    map(vec![
        ("m_Center", floats(&XYZ, &a.center)),
        ("m_Extent", floats(&XYZ, &a.extent)),
    ])
}

pub fn stream<'a>(s: &StreamInfo<'_>) -> Value<'a> {
    map(vec![
        ("offset", int(s.offset as i64)),
        ("size", int(s.size)),
        ("path", text(&s.path)),
    ])
}

pub fn settings<'a>(s: &TextureSettings) -> Value<'a> {
    map(vec![
        ("m_FilterMode", int(s.filter_mode)),
        ("m_Aniso", int(s.aniso)),
        ("m_MipBias", float(s.mip_bias)),
        ("m_WrapU", int(s.wrap_u)),
        ("m_WrapV", int(s.wrap_v)),
        ("m_WrapW", int(s.wrap_w)),
    ])
}

/// A `map<string, T>` as the generic reader builds it: keyed by `first`, last duplicate wins.
fn string_map<'a, T>(list: &[(Cow<'_, str>, T)], f: impl Fn(&T) -> Value<'a>) -> Value<'a> {
    let mut out = BTreeMap::new();
    for (k, v) in list {
        out.insert(k.to_string(), f(v));
    }
    Value::Map(out)
}

impl<'a> Mirror<'a> for GameObject<'_> {
    fn mirror(&self) -> Value<'a> {
        map(vec![
            (
                "m_Component",
                array(&self.components, |c| map(vec![("component", pptr(c))])),
            ),
            ("m_Layer", int(self.layer)),
            ("m_Name", text(&self.name)),
            ("m_Tag", int(self.tag)),
            ("m_IsActive", Value::Bool(self.is_active)),
        ])
    }
}

impl<'a> Mirror<'a> for Transform {
    fn mirror(&self) -> Value<'a> {
        map(vec![
            ("m_GameObject", pptr(&self.game_object)),
            ("m_LocalRotation", floats(&XYZW, &self.local_rotation)),
            ("m_LocalPosition", floats(&XYZ, &self.local_position)),
            ("m_LocalScale", floats(&XYZ, &self.local_scale)),
            ("m_Children", array(&self.children, pptr)),
            ("m_Father", pptr(&self.father)),
        ])
    }
}

impl<'a> Mirror<'a> for MeshFilter {
    fn mirror(&self) -> Value<'a> {
        map(vec![
            ("m_GameObject", pptr(&self.game_object)),
            ("m_Mesh", pptr(&self.mesh)),
        ])
    }
}

impl<'a> Mirror<'a> for MeshRenderer {
    fn mirror(&self) -> Value<'a> {
        map(vec![
            ("m_GameObject", pptr(&self.game_object)),
            ("m_Enabled", Value::Bool(self.enabled)),
            ("m_CastShadows", int(self.cast_shadows)),
            ("m_ReceiveShadows", int(self.receive_shadows)),
            ("m_DynamicOccludee", int(self.dynamic_occludee)),
            ("m_StaticShadowCaster", int(self.static_shadow_caster)),
            ("m_MotionVectors", int(self.motion_vectors)),
            ("m_LightProbeUsage", int(self.light_probe_usage)),
            ("m_ReflectionProbeUsage", int(self.reflection_probe_usage)),
            ("m_RayTracingMode", int(self.ray_tracing_mode)),
            ("m_RayTraceProcedural", int(self.ray_trace_procedural)),
            (
                "m_RayTracingAccelStructBuildFlagsOverride",
                int(self.ray_tracing_accel_struct_build_flags_override),
            ),
            (
                "m_RayTracingAccelStructBuildFlags",
                int(self.ray_tracing_accel_struct_build_flags),
            ),
            ("m_SmallMeshCulling", int(self.small_mesh_culling)),
            ("m_ForceMeshLod", int(self.force_mesh_lod)),
            (
                "m_MeshLodSelectionBias",
                float(self.mesh_lod_selection_bias),
            ),
            ("m_RenderingLayerMask", int(self.rendering_layer_mask)),
            ("m_RendererPriority", int(self.renderer_priority)),
            ("m_LightmapIndex", int(self.lightmap_index)),
            ("m_LightmapIndexDynamic", int(self.lightmap_index_dynamic)),
            (
                "m_LightmapTilingOffset",
                floats(&XYZW, &self.lightmap_tiling_offset),
            ),
            (
                "m_LightmapTilingOffsetDynamic",
                floats(&XYZW, &self.lightmap_tiling_offset_dynamic),
            ),
            ("m_Materials", array(&self.materials, pptr)),
            (
                "m_StaticBatchInfo",
                map(vec![
                    ("firstSubMesh", int(self.static_batch_first_submesh)),
                    ("subMeshCount", int(self.static_batch_submesh_count)),
                ]),
            ),
            ("m_StaticBatchRoot", pptr(&self.static_batch_root)),
            ("m_ProbeAnchor", pptr(&self.probe_anchor)),
            (
                "m_LightProbeVolumeOverride",
                pptr(&self.light_probe_volume_override),
            ),
            ("m_SortingLayerID", int(self.sorting_layer_id)),
            ("m_SortingLayer", int(self.sorting_layer)),
            ("m_SortingOrder", int(self.sorting_order)),
            ("m_MaskInteraction", int(self.mask_interaction)),
            (
                "m_AdditionalVertexStreams",
                pptr(&self.additional_vertex_streams),
            ),
            (
                "m_EnlightenVertexStream",
                pptr(&self.enlighten_vertex_stream),
            ),
        ])
    }
}

impl<'a> Mirror<'a> for Material<'_> {
    fn mirror(&self) -> Value<'a> {
        let saved = map(vec![
            (
                "m_TexEnvs",
                string_map(&self.tex_envs, |t| {
                    map(vec![
                        ("m_Texture", pptr(&t.texture)),
                        ("m_Scale", floats(&XYZ[..2], &t.scale)),
                        ("m_Offset", floats(&XYZ[..2], &t.offset)),
                    ])
                }),
            ),
            ("m_Ints", string_map(&self.ints, |i| int(*i))),
            ("m_Floats", string_map(&self.floats, |f| float(*f))),
            (
                "m_Colors",
                string_map(&self.colors, |c| floats(&["r", "g", "b", "a"], c)),
            ),
        ]);
        map(vec![
            ("m_Name", text(&self.name)),
            ("m_Shader", pptr(&self.shader)),
            ("m_ValidKeywords", array(&self.valid_keywords, |k| text(k))),
            (
                "m_InvalidKeywords",
                array(&self.invalid_keywords, |k| text(k)),
            ),
            ("m_LightmapFlags", int(self.lightmap_flags)),
            (
                "m_EnableInstancingVariants",
                Value::Bool(self.enable_instancing_variants),
            ),
            ("m_DoubleSidedGI", Value::Bool(self.double_sided_gi)),
            ("m_CustomRenderQueue", int(self.custom_render_queue)),
            (
                "stringTagMap",
                string_map(&self.string_tag_map, |v| text(v)),
            ),
            (
                "disabledShaderPasses",
                array(&self.disabled_shader_passes, |p| text(p)),
            ),
            ("m_SavedProperties", saved),
            (
                "m_BuildTextureStacks",
                array(&self.build_texture_stacks, |(g, i)| {
                    map(vec![("groupName", text(g)), ("itemName", text(i))])
                }),
            ),
        ])
    }
}
