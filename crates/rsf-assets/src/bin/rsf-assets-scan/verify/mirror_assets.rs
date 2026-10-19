//! `Mirror` for Mesh and the texture classes.

use super::mirror::{
    Mirror, XYZ, aabb, array, float, floats, int, map, pptr, settings, stream, text,
};
use rsf_assets::Value;
use rsf_assets::typed::{
    BlendShapes, CompressedMesh, Cubemap, IndexFormat, Mesh, MeshLodInfo, PackedBitVector,
    Texture2D, Texture2DArray,
};

const MATRIX: [&str; 16] = [
    "e00", "e01", "e02", "e03", "e10", "e11", "e12", "e13", "e20", "e21", "e22", "e23", "e30",
    "e31", "e32", "e33",
];

fn shapes<'a>(s: &BlendShapes<'_>) -> Value<'a> {
    map(vec![
        (
            "vertices",
            array(&s.vertices, |v| {
                map(vec![
                    ("vertex", floats(&XYZ, &v.vertex)),
                    ("normal", floats(&XYZ, &v.normal)),
                    ("tangent", floats(&XYZ, &v.tangent)),
                    ("index", int(v.index)),
                ])
            }),
        ),
        (
            "shapes",
            array(&s.shapes, |m| {
                map(vec![
                    ("firstVertex", int(m.first_vertex)),
                    ("vertexCount", int(m.vertex_count)),
                    ("hasNormals", Value::Bool(m.has_normals)),
                    ("hasTangents", Value::Bool(m.has_tangents)),
                ])
            }),
        ),
        (
            "channels",
            array(&s.channels, |c| {
                map(vec![
                    ("name", text(&c.name)),
                    ("nameHash", int(c.name_hash)),
                    ("frameIndex", int(c.frame_index)),
                    ("frameCount", int(c.frame_count)),
                ])
            }),
        ),
        ("fullWeights", array(&s.full_weights, |f| float(*f))),
    ])
}

fn packed<'a>(p: &PackedBitVector<'a>) -> Value<'a> {
    let mut fields = vec![("m_NumItems", int(p.num_items))];
    if let Some((range, start)) = p.range_start {
        fields.push(("m_Range", float(range)));
        fields.push(("m_Start", float(start)));
    }
    fields.push(("m_Data", Value::Bytes(p.data)));
    fields.push(("m_BitSize", int(p.bit_size)));
    map(fields)
}

fn compressed<'a>(c: &CompressedMesh<'a>) -> Value<'a> {
    map(vec![
        ("m_Vertices", packed(&c.vertices)),
        ("m_UV", packed(&c.uv)),
        ("m_Normals", packed(&c.normals)),
        ("m_Tangents", packed(&c.tangents)),
        ("m_Weights", packed(&c.weights)),
        ("m_NormalSigns", packed(&c.normal_signs)),
        ("m_TangentSigns", packed(&c.tangent_signs)),
        ("m_FloatColors", packed(&c.float_colors)),
        ("m_BoneIndices", packed(&c.bone_indices)),
        ("m_Triangles", packed(&c.triangles)),
        ("m_UVInfo", int(c.uv_info)),
    ])
}

fn lod<'a>(l: &MeshLodInfo) -> Value<'a> {
    map(vec![
        (
            "m_LodSelectionCurve",
            map(vec![
                ("m_LodSlope", float(l.lod_slope)),
                ("m_LodBias", float(l.lod_bias)),
            ]),
        ),
        ("m_NumLevels", int(l.num_levels)),
        (
            "m_SubMeshes",
            array(&l.submeshes, |levels| {
                map(vec![(
                    "m_Levels",
                    array(levels, |r| {
                        map(vec![
                            ("m_IndexStart", int(r.index_start)),
                            ("m_IndexCount", int(r.index_count)),
                        ])
                    }),
                )])
            }),
        ),
    ])
}

impl<'a> Mirror<'a> for Mesh<'a> {
    fn mirror(&self) -> Value<'a> {
        let vertex_data = map(vec![
            ("m_VertexCount", int(self.vertex_count)),
            (
                "m_Channels",
                array(&self.channels, |c| {
                    map(vec![
                        ("stream", int(c.stream)),
                        ("offset", int(c.offset)),
                        ("format", int(c.format)),
                        ("dimension", int(c.dimension)),
                    ])
                }),
            ),
            ("m_DataSize", Value::Bytes(self.vertex_data)),
        ]);
        let submesh = |s: &rsf_assets::typed::SubMesh| {
            map(vec![
                ("firstByte", int(s.first_byte)),
                ("indexCount", int(s.index_count)),
                ("topology", int(s.topology)),
                ("baseVertex", int(s.base_vertex)),
                ("firstVertex", int(s.first_vertex)),
                ("vertexCount", int(s.vertex_count)),
                ("localAABB", aabb(&s.local_aabb)),
            ])
        };
        let words = |w: &u32| int(*w);
        map(vec![
            ("m_Name", text(&self.name)),
            ("m_SubMeshes", array(&self.submeshes, submesh)),
            ("m_Shapes", shapes(&self.shapes)),
            (
                "m_BindPose",
                array(&self.bind_poses, |m| floats(&MATRIX, m)),
            ),
            ("m_BoneNameHashes", array(&self.bone_name_hashes, words)),
            ("m_RootBoneNameHash", int(self.root_bone_name_hash)),
            (
                "m_BonesAABB",
                array(&self.bones_aabb, |(lo, hi)| {
                    map(vec![
                        ("m_Min", floats(&XYZ, lo)),
                        ("m_Max", floats(&XYZ, hi)),
                    ])
                }),
            ),
            (
                "m_VariableBoneCountWeights",
                map(vec![(
                    "m_Data",
                    array(&self.variable_bone_count_weights, words),
                )]),
            ),
            ("m_MeshCompression", int(self.mesh_compression)),
            ("m_IsReadable", Value::Bool(self.is_readable)),
            ("m_KeepVertices", Value::Bool(self.keep_vertices)),
            ("m_KeepIndices", Value::Bool(self.keep_indices)),
            (
                "m_IndexFormat",
                int(match self.index_format {
                    IndexFormat::U16 => 0,
                    IndexFormat::U32 => 1,
                }),
            ),
            ("m_IndexBuffer", Value::Bytes(self.index_buffer)),
            ("m_VertexData", vertex_data),
            ("m_CompressedMesh", compressed(&self.compressed)),
            ("m_LocalAABB", aabb(&self.local_aabb)),
            ("m_MeshUsageFlags", int(self.mesh_usage_flags)),
            ("m_CookingOptions", int(self.cooking_options)),
            (
                "m_BakedConvexCollisionMesh",
                Value::Bytes(self.baked_convex_collision_mesh),
            ),
            (
                "m_BakedTriangleCollisionMesh",
                Value::Bytes(self.baked_triangle_collision_mesh),
            ),
            ("m_MeshMetrics[0]", float(self.mesh_metrics[0])),
            ("m_MeshMetrics[1]", float(self.mesh_metrics[1])),
            ("m_StreamData", stream(&self.stream)),
            ("m_MeshLodInfo", lod(&self.lod_info)),
        ])
    }
}

fn texture_fields<'a>(t: &Texture2D<'a>) -> Vec<(&'static str, Value<'a>)> {
    vec![
        ("m_Name", text(&t.name)),
        (
            "m_IsAlphaChannelOptional",
            Value::Bool(t.is_alpha_channel_optional),
        ),
        ("m_Width", int(t.width)),
        ("m_Height", int(t.height)),
        ("m_CompleteImageSize", int(t.complete_image_size)),
        ("m_MipsStripped", int(t.mips_stripped)),
        ("m_TextureFormat", int(t.texture_format)),
        ("m_MipCount", int(t.mip_count)),
        ("m_IsReadable", Value::Bool(t.is_readable)),
        ("m_IsPreProcessed", Value::Bool(t.is_preprocessed)),
        ("m_IgnoreMipmapLimit", Value::Bool(t.ignore_mipmap_limit)),
        ("m_MipmapLimitGroupName", text(&t.mipmap_limit_group_name)),
        ("m_StreamingMipmaps", Value::Bool(t.streaming_mipmaps)),
        (
            "m_StreamingMipmapsPriority",
            int(t.streaming_mipmaps_priority),
        ),
        ("m_ImageCount", int(t.image_count)),
        ("m_TextureDimension", int(t.texture_dimension)),
        ("m_TextureSettings", settings(&t.settings)),
        ("m_LightmapFormat", int(t.lightmap_format)),
        ("m_ColorSpace", int(t.color_space)),
        ("m_PlatformBlob", Value::Bytes(t.platform_blob)),
        ("image data", Value::Bytes(t.image_data)),
        ("m_StreamData", stream(&t.stream)),
    ]
}

impl<'a> Mirror<'a> for Texture2D<'a> {
    fn mirror(&self) -> Value<'a> {
        map(texture_fields(self))
    }
}

impl<'a> Mirror<'a> for Cubemap<'a> {
    fn mirror(&self) -> Value<'a> {
        let mut fields = texture_fields(&self.texture);
        fields.push(("m_SourceTextures", array(&self.source_textures, pptr)));
        map(fields)
    }
}

impl<'a> Mirror<'a> for Texture2DArray<'a> {
    fn mirror(&self) -> Value<'a> {
        map(vec![
            ("m_Name", text(&self.name)),
            (
                "m_IsAlphaChannelOptional",
                Value::Bool(self.is_alpha_channel_optional),
            ),
            ("m_ColorSpace", int(self.color_space)),
            ("m_Format", int(self.graphics_format)),
            ("m_Width", int(self.width)),
            ("m_Height", int(self.height)),
            ("m_Depth", int(self.depth)),
            ("m_MipCount", int(self.mip_count)),
            ("m_MipsStripped", int(self.mips_stripped)),
            ("m_DataSize", int(self.data_size)),
            ("m_TextureSettings", settings(&self.settings)),
            ("m_UsageMode", int(self.usage_mode)),
            ("m_IsReadable", Value::Bool(self.is_readable)),
            ("m_IgnoreMipmapLimit", Value::Bool(self.ignore_mipmap_limit)),
            (
                "m_MipmapLimitGroupName",
                text(&self.mipmap_limit_group_name),
            ),
            ("image data", Value::Bytes(self.image_data)),
            ("m_StreamData", stream(&self.stream)),
        ])
    }
}
