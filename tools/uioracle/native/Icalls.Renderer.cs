using System.Runtime.CompilerServices;

namespace UiNative;

/// <summary>What a CanvasRenderer was handed: its cull flag and pop state (stores) and each mesh / material / texture call, counted.</summary>
public sealed class RenderState
{
    public bool Cull;
    public int Meshes;
    public int Materials;
    public int Clears;
    /// What `Renderers.Snapshot` returned at the last SetMesh; null after a Clear.
    public object Mesh;
    public NObj Material;
    public NObj Texture;
    public bool HasPop;
    public int PopCount;
    public NObj Pop;
}

public static class Renderers
{
    static readonly ConditionalWeakTable<NObj, RenderState> States = new();

    /// Called at every SetMesh: a kind reads the mesh being handed over (the managed side still holds it).
    public static Func<object> Snapshot;

    /// `Canvas.GetDefaultCanvasMaterial()`; null unless a kind makes one.
    public static NObj DefaultMaterial;

    public static RenderState Of(NObj renderer) => States.GetOrCreateValue(renderer);

    public static RenderState Of(UnityEngine.CanvasRenderer renderer) => Of(World.Get<NObj>(Icalls.Ptr(renderer)));

    public static NObj Model(UnityEngine.Object o) => o is null ? null : Object(Icalls.Ptr(o));

    internal static NObj Object(IntPtr p) => p == IntPtr.Zero ? null : World.Get<NObj>(p);
}

public static unsafe partial class Icalls
{
    static RenderState Render(IntPtr self) => Renderers.Of(World.Get<NObj>(self));

    internal static void SetMesh(IntPtr self)
    {
        var state = Render(self);
        (state.Meshes, state.Mesh) = (state.Meshes + 1, Renderers.Snapshot?.Invoke());
    }

    internal static void ClearRenderer(IntPtr self)
    {
        var state = Render(self);
        (state.Clears, state.Mesh) = (state.Clears + 1, null);
    }

    public static void UnityEngine_CanvasRenderer__SetSecondaryTextureCount_Injected(IntPtr self, int count) { }

    public static void UnityEngine_CanvasRenderer__set_hasPopInstruction_Injected(IntPtr self, bool value) => Render(self).HasPop = value;

    public static void UnityEngine_CanvasRenderer__set_popMaterialCount_Injected(IntPtr self, int value) => Render(self).PopCount = value;

    public static void UnityEngine_CanvasRenderer__SetPopMaterial_Injected(IntPtr self, IntPtr material, int index) => Render(self).Pop = Renderers.Object(material);

    /// StencilMaterial drops a material no mask uses; a renderer last handed it keeps reading its properties.
    public static void UnityEngine_Object__Destroy_Injected(IntPtr obj, float t) { }

    /// No shader property is flagged as the main texture: `Material.mainTexture` reads `_MainTex`.
    public static int UnityEngine_Material__GetFirstPropertyNameIdByAttribute_Injected(IntPtr self, UnityEngine.Rendering.ShaderPropertyFlags attributeFlag) => -1;

    internal static void SetMaterial(IntPtr self, IntPtr material)
    {
        var state = Render(self);
        (state.Materials, state.Material) = (state.Materials + 1, Renderers.Object(material));
    }
}
