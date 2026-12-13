using System.Collections;
using UnityEngine;

namespace UiNative;

public sealed class NCanvasGroup : NComponent
{
    public float Alpha = 1f;
    public bool Interactable = true;
    public bool BlocksRaycasts = true;
    public bool IgnoreParentGroups;
}

public sealed class NCanvasRenderer : NComponent
{
    public Color Color = Color.white;
}

/// What Graphic and Selectable need of the native side: CanvasGroup, the canvas renderer's colour, a canvas' render settings.
public static unsafe partial class Icalls
{
    static NCanvasGroup G(IntPtr self) => World.Get<NCanvasGroup>(self);

    static void Set<T>(NCanvasGroup g, ref T field, T value)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return;
        field = value;
        World.CanvasGroupChanged(g.Go);
    }

    public static float UnityEngine_CanvasGroup__get_alpha_Injected(IntPtr self) => G(self).Alpha;

    public static void UnityEngine_CanvasGroup__set_alpha_Injected(IntPtr self, float value) => Set(G(self), ref G(self).Alpha, value);

    public static bool UnityEngine_CanvasGroup__get_interactable_Injected(IntPtr self) => G(self).Interactable;

    public static void UnityEngine_CanvasGroup__set_interactable_Injected(IntPtr self, bool value) => Set(G(self), ref G(self).Interactable, value);

    public static bool UnityEngine_CanvasGroup__get_blocksRaycasts_Injected(IntPtr self) => G(self).BlocksRaycasts;

    public static void UnityEngine_CanvasGroup__set_blocksRaycasts_Injected(IntPtr self, bool value) => Set(G(self), ref G(self).BlocksRaycasts, value);

    public static bool UnityEngine_CanvasGroup__get_ignoreParentGroups_Injected(IntPtr self) => G(self).IgnoreParentGroups;

    public static void UnityEngine_CanvasGroup__set_ignoreParentGroups_Injected(IntPtr self, bool value) => Set(G(self), ref G(self).IgnoreParentGroups, value);

    public static void UnityEngine_MonoBehaviour__StopCoroutineFromEnumeratorManaged_Injected(IntPtr self, IEnumerator routine) => Routines.Stop(routine);

    public static IntPtr UnityEngine_Texture2D__get_whiteTexture_Injected()
    {
        var model = new NTexture { Width = 4, Height = 4 };
        TmpWorld.New<Texture2D>(model);
        return World.HandleOf(model);
    }

    public static IntPtr UnityEngine_Canvas__GetDefaultCanvasMaterial_Injected() => World.HandleOf(Renderers.DefaultMaterial);

    public static bool UnityEngine_Canvas__get_pixelPerfect_Injected(IntPtr self) => false;

    public static void UnityEngine_CanvasRenderer__SetAlphaTexture_Injected(IntPtr self, IntPtr texture) { }

    public static int UnityEngine_Mesh__get_subMeshCount_Injected(IntPtr self) => 1;
}
