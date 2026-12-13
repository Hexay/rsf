using System.Runtime.CompilerServices;
using UnityEngine;

namespace UiNative;

public sealed class NSprite : NObj
{
    public Rect Rect;
    public Vector4 Border;
    public Vector2 Pivot;
    public float PixelsPerUnit;
    public NObj Texture;
    public Vector4 OuterUv;
    public Vector4 InnerUv;
    public Vector4 Padding;
    public bool Packed;
}

/// <summary>
/// Sprites and textures as a graphic's mesh reads them: every metric is a stored scenario input, nothing is
/// derived here. OUR model (docs/client/UI-PORT.md § Native model).
/// </summary>
public static class Sprites
{
    sealed class TextureInfo
    {
        public Vector2 TexelSize;
        public TextureWrapMode Wrap;
    }

    static readonly ConditionalWeakTable<NObj, TextureInfo> Info = new();

    public static Texture2D Texture(int width, int height, Vector2 texelSize, TextureWrapMode wrap)
    {
        var texture = TmpWorld.Texture(width, height);
        Info.Add(World.Get<NObj>(Icalls.Ptr(texture)), new TextureInfo { TexelSize = texelSize, Wrap = wrap });
        return texture;
    }

    public static Sprite Create(NSprite model, Texture2D texture)
    {
        model.Texture = texture is null ? null : World.Get<NObj>(Icalls.Ptr(texture));
        return TmpWorld.New<Sprite>(model);
    }

    /// A texture made elsewhere (Texture2D.whiteTexture): 1 / size, clamped.
    internal static Vector2 TexelSize(NObj texture) =>
        Info.TryGetValue(texture, out var info) ? info.TexelSize : new Vector2(1f / ((NTexture)texture).Width, 1f / ((NTexture)texture).Height);

    internal static TextureWrapMode Wrap(NObj texture) => Info.TryGetValue(texture, out var info) ? info.Wrap : TextureWrapMode.Clamp;
}

public static unsafe partial class Icalls
{
    static readonly System.Reflection.FieldInfo ObjectPtr =
        typeof(UnityEngine.Object).GetField("m_CachedPtr", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);

    internal static IntPtr Ptr(UnityEngine.Object o) => (IntPtr)ObjectPtr.GetValue(o);

    static NSprite S(IntPtr self) => World.Get<NSprite>(self);

    public static void UnityEngine_Sprite__get_rect_Injected(IntPtr self, out Rect ret) => ret = S(self).Rect;

    public static void UnityEngine_Sprite__get_border_Injected(IntPtr self, out Vector4 ret) => ret = S(self).Border;

    public static void UnityEngine_Sprite__get_pivot_Injected(IntPtr self, out Vector2 ret) => ret = S(self).Pivot;

    public static float UnityEngine_Sprite__get_pixelsPerUnit_Injected(IntPtr self) => S(self).PixelsPerUnit;

    public static IntPtr UnityEngine_Sprite__get_texture_Injected(IntPtr self) => World.HandleOf(S(self).Texture);

    public static IntPtr UnityEngine_Sprite__get_associatedAlphaSplitTexture_Injected(IntPtr self) => IntPtr.Zero;

    public static int UnityEngine_Sprite__GetPacked_Injected(IntPtr self) => S(self).Packed ? 1 : 0;

    public static int UnityEngine_Sprite__GetSecondaryTextureCount_Injected(IntPtr self) => 0;

    public static void UnityEngine_Sprite__GetOuterUVs_Injected(IntPtr self, out Vector4 ret) => ret = S(self).OuterUv;

    public static void UnityEngine_Sprite__GetInnerUVs_Injected(IntPtr self, out Vector4 ret) => ret = S(self).InnerUv;

    public static void UnityEngine_Sprite__GetPadding_Injected(IntPtr self, out Vector4 ret) => ret = S(self).Padding;

    public static void UnityEngine_Texture__get_texelSize_Injected(IntPtr self, out Vector2 ret) => ret = Sprites.TexelSize(World.Get<NObj>(self));

    public static TextureWrapMode UnityEngine_Texture__get_wrapMode_Injected(IntPtr self) => Sprites.Wrap(World.Get<NObj>(self));

    public static TextureFormat UnityEngine_Texture2D__get_format_Injected(IntPtr self) => TextureFormat.RGBA32;

    public static bool UnityEngine_Texture2D__get_isReadable_Injected(IntPtr self) => true;

    public static bool UnityEngine_Experimental_Rendering_GraphicsFormatUtility__IsCrunchFormat(TextureFormat format) => false;

    /// One UIVertex per index: the triangle list unshared.
    public static void UnityEngine_CanvasRenderer__CreateUIVertexStreamInternal(object verts, object positions, object colors, object uv0S, object uv1S, object uv2S, object uv3S, object normals, object tangents, object indices)
    {
        var stream = (System.Collections.IList)verts;
        var streams = new[] { positions, colors, uv0S, uv1S, uv2S, uv3S, normals, tangents }.Cast<System.Collections.IList>().ToArray();
        var fields = Fields(verts);
        stream.Clear();
        foreach (int i in (List<int>)indices)
        {
            object vertex = Activator.CreateInstance(fields[0].DeclaringType);
            for (int f = 0; f < fields.Length; f++) fields[f].SetValue(vertex, streams[f][i]);
            stream.Add(vertex);
        }
    }

    /// UIVertex lives in a module this project does not reference: its fields by name, in the order of the streams.
    static System.Reflection.FieldInfo[] Fields(object verts)
    {
        var vertex = verts.GetType().GetGenericArguments()[0];
        return new[] { "position", "color", "uv0", "uv1", "uv2", "uv3", "normal", "tangent" }.Select(name => vertex.GetField(name)).ToArray();
    }

    /// Appends each vertex to the streams.
    public static void UnityEngine_CanvasRenderer__SplitUIVertexStreamsInternal(object verts, object positions, object colors, object uv0S, object uv1S, object uv2S, object uv3S, object normals, object tangents)
    {
        var streams = new[] { positions, colors, uv0S, uv1S, uv2S, uv3S, normals, tangents }.Cast<System.Collections.IList>().ToArray();
        var fields = Fields(verts);
        foreach (object vertex in (System.Collections.IList)verts)
            for (int f = 0; f < fields.Length; f++) streams[f].Add(fields[f].GetValue(vertex));
    }

    /// Indices 0, 1, 2, … one per vertex: no vertex is shared after a split.
    public static void UnityEngine_CanvasRenderer__SplitIndicesStreamsInternal(object verts, object indices)
    {
        for (int i = 0; i < ((System.Collections.IList)verts).Count; i++) ((List<int>)indices).Add(i);
    }
}
