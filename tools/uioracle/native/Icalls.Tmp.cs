using System.Runtime.InteropServices;
using UnityEngine;
using UnityEngine.Rendering;

namespace UiNative;

/// TextMeshPro's asset side (TmpWorld): names, shader ids, the material property bag, mesh and canvas-renderer stores.
public static unsafe partial class Icalls
{
    public static void UnityEngine_Bindings_BindingsAllocator__Free(void* ptr) => Marshal.FreeHGlobal((IntPtr)ptr);

    public static IntPtr Unity_Profiling_LowLevel_Unsafe_ProfilerUnsafeUtility__CreateMarker_Injected(ushort categoryId, Unity.Profiling.LowLevel.MarkerFlags flags, int metadataCount) => IntPtr.Zero;

    public static void Unity_Profiling_LowLevel_Unsafe_ProfilerUnsafeUtility__BeginSample(IntPtr markerPtr) { }

    public static void Unity_Profiling_LowLevel_Unsafe_ProfilerUnsafeUtility__EndSample(IntPtr markerPtr) { }

    public static void UnityEngine_Object__GetName_Injected__raw(IntPtr self, IntPtr ret) => TmpWorld.Out(ret, TmpWorld.Name(self));

    public static void UnityEngine_Object__SetName_Injected__raw(IntPtr self, IntPtr name) => TmpWorld.SetName(self, TmpWorld.In(name));

    public static HideFlags UnityEngine_Object__get_hideFlags_Injected(IntPtr self) => HideFlags.None;

    public static void UnityEngine_Object__set_hideFlags_Injected(IntPtr self, HideFlags value) { }

    public static void UnityEngine_ScriptableObject__CreateScriptableObject(ScriptableObject self) => World.Register(new NObj(), self);

    public static int UnityEngine_Shader__PropertyToID_Injected__raw(IntPtr name) => TmpWorld.PropertyId(TmpWorld.In(name));

    public static IntPtr UnityEngine_ResourcesAPIInternal__FindShaderByName_Injected() => IntPtr.Zero;

    static NMaterial M(IntPtr self) => World.Get<NMaterial>(self);

    public static void UnityEngine_Material__CreateWithShader_Injected(Material self, IntPtr shader) =>
        World.Register(new NMaterial { Shader = World.Get<NObj>(shader) }, self);

    public static void UnityEngine_Material__CreateWithMaterial_Injected(Material self, IntPtr source)
    {
        var from = M(source);
        var copy = World.Register(new NMaterial { Shader = from.Shader, Floats = new(from.Floats), Colors = new(from.Colors), Textures = new(from.Textures), Keywords = new(from.Keywords) }, self);
        TmpWorld.SetName(copy.Ptr, TmpWorld.Name(source));
    }

    public static IntPtr UnityEngine_Material__get_shader_Injected(IntPtr self) => World.HandleOf(M(self).Shader);

    /// A property exists when the font's dumped material carries a value for it.
    public static bool UnityEngine_Material__HasProperty_Injected(IntPtr self, int nameID) =>
        M(self).Floats.ContainsKey(nameID) || M(self).Colors.ContainsKey(nameID) || M(self).Textures.ContainsKey(nameID);

    public static bool UnityEngine_Material__HasFloatImpl_Injected(IntPtr self, int name) => M(self).Floats.ContainsKey(name);

    public static bool UnityEngine_Material__HasTextureImpl_Injected(IntPtr self, int name) => M(self).Textures.ContainsKey(name);

    public static void UnityEngine_Material__SetFloatImpl_Injected(IntPtr self, int name, float value) => M(self).Floats[name] = value;

    public static float UnityEngine_Material__GetFloatImpl_Injected(IntPtr self, int name) => M(self).Floats.GetValueOrDefault(name);

    public static void UnityEngine_Material__SetColorImpl_Injected(IntPtr self, int name, ref Color value) => M(self).Colors[name] = value;

    public static void UnityEngine_Material__GetColorImpl_Injected(IntPtr self, int name, out Color ret) => ret = M(self).Colors.GetValueOrDefault(name);

    public static void UnityEngine_Material__SetTextureImpl_Injected(IntPtr self, int name, IntPtr value) => M(self).Textures[name] = value == IntPtr.Zero ? null : World.Get<NObj>(value);

    public static IntPtr UnityEngine_Material__GetTextureImpl_Injected(IntPtr self, int name) => World.HandleOf(M(self).Textures.GetValueOrDefault(name));

    public static string[] UnityEngine_Material__GetShaderKeywords_Injected(IntPtr self) => [.. M(self).Keywords];

    public static void UnityEngine_Material__SetShaderKeywords_Injected(IntPtr self, string[] names) => M(self).Keywords = [.. names];

    public static void UnityEngine_Material__EnableKeyword_Injected__raw(IntPtr self, IntPtr keyword) => M(self).Keywords.Add(TmpWorld.In(keyword));

    public static void UnityEngine_Material__DisableKeyword_Injected__raw(IntPtr self, IntPtr keyword) => M(self).Keywords.Remove(TmpWorld.In(keyword));

    public static bool UnityEngine_Material__IsKeywordEnabled_Injected__raw(IntPtr self, IntPtr keyword) => M(self).Keywords.Contains(TmpWorld.In(keyword));

    public static int UnityEngine_Texture__GetDataWidth_Injected(IntPtr self) => World.Get<NTexture>(self).Width;

    public static int UnityEngine_Texture__GetDataHeight_Injected(IntPtr self) => World.Get<NTexture>(self).Height;

    public static void UnityEngine_Mesh__Internal_Create(Mesh mono) => World.Register(new NMesh(), mono);

    public static bool UnityEngine_Mesh__get_canAccess_Injected(IntPtr self) => true;

    public static void UnityEngine_Mesh__MarkDynamicImpl_Injected(IntPtr self) { }

    public static void UnityEngine_Mesh__ClearImpl_Injected(IntPtr self, bool keepVertexLayout)
    {
        World.Get<NMesh>(self).Channels.Clear();
        World.Get<NMesh>(self).Indices = Array.Empty<int>();
    }

    public static void UnityEngine_Mesh__SetArrayForChannelImpl_Injected(IntPtr self, VertexAttribute channel, VertexAttributeFormat format, int dim, Array values, int arraySize, int valuesStart, int valuesCount, MeshUpdateFlags flags) =>
        World.Get<NMesh>(self).Channels[channel] = values;

    public static void UnityEngine_Mesh__SetIndicesImpl_Injected(IntPtr self, int submesh, MeshTopology topology, IndexFormat indicesFormat, Array indices, int arrayStart, int arraySize, bool calculateBounds, int baseVertex, int meshlod) =>
        World.Get<NMesh>(self).Indices = indices;

    public static void UnityEngine_Mesh__RecalculateBoundsImpl_Injected(IntPtr self, MeshUpdateFlags flags) { }

    public static void UnityEngine_Mesh__set_bounds_Injected(IntPtr self, ref Bounds value) { }

    public static IntPtr UnityEngine_Canvas__get_worldCamera_Injected(IntPtr self) => IntPtr.Zero;

    static readonly Dictionary<IntPtr, AdditionalCanvasShaderChannels> ShaderChannels = new();

    public static AdditionalCanvasShaderChannels UnityEngine_Canvas__get_additionalShaderChannels_Injected(IntPtr self) => ShaderChannels.GetValueOrDefault(self);

    public static void UnityEngine_Canvas__set_additionalShaderChannels_Injected(IntPtr self, AdditionalCanvasShaderChannels value) => ShaderChannels[self] = value;

    /// No rotation in this world: the product of the local scales up to the root, the object's own first.
    public static void UnityEngine_Transform__get_lossyScale_Injected(IntPtr self, out Vector3 ret)
    {
        ret = new Vector3(1f, 1f, 1f);
        for (var t = World.Get<NTransform>(self); t is not null; t = t.Parent) ret = Vector3.Scale(ret, t.LocalScale);
    }

    // TMP_SubMeshUI (a fallback font's sub object) copies its parent's layer.
    public static int UnityEngine_GameObject__get_layer_Injected(IntPtr self) => 0;

    public static void UnityEngine_GameObject__set_layer_Injected(IntPtr self, int value) { }

    public static bool UnityEngine_Canvas__get_overrideSorting_Injected(IntPtr self) => false;

    public static void UnityEngine_CanvasRenderer__SetMesh_Injected(IntPtr self, IntPtr mesh) => SetMesh(self);

    public static void UnityEngine_CanvasRenderer__Clear_Injected(IntPtr self) => ClearRenderer(self);

    public static void UnityEngine_CanvasRenderer__SetColor_Injected(IntPtr self, ref Color color) => World.Get<NCanvasRenderer>(self).Color = color;

    public static void UnityEngine_CanvasRenderer__GetColor_Injected(IntPtr self, out Color ret) => ret = World.Get<NCanvasRenderer>(self).Color;

    public static void UnityEngine_CanvasRenderer__set_materialCount_Injected(IntPtr self, int value) { }

    public static void UnityEngine_CanvasRenderer__SetMaterial_Injected(IntPtr self, IntPtr material, int index) => SetMaterial(self, material);

    public static void UnityEngine_CanvasRenderer__SetTexture_Injected(IntPtr self, IntPtr texture) => Render(self).Texture = Renderers.Object(texture);

    public static void UnityEngine_CanvasRenderer__set_cull_Injected(IntPtr self, bool value) => Render(self).Cull = value;

    public static bool UnityEngine_CanvasRenderer__get_cull_Injected(IntPtr self) => Render(self).Cull;

    public static void UnityEngine_CanvasRenderer__set_cullTransparentMesh_Injected(IntPtr self, bool value) { }

    public static bool UnityEngine_CanvasRenderer__get_cullTransparentMesh_Injected(IntPtr self) => false;
}
