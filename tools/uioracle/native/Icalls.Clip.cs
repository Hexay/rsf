using System.Runtime.CompilerServices;
using UnityEngine;

namespace UiNative;

/// <summary>What a CanvasRenderer was last told about its clip rect, and how often.</summary>
public sealed class ClipState
{
    public bool Enabled;
    public Rect Rect;
    public Vector2 Softness;
    /// EnableRectClipping + DisableRectClipping calls so far.
    public int Calls;
}

public static class Clips
{
    static readonly ConditionalWeakTable<NObj, ClipState> States = new();

    /// `CanvasRenderer.hasMoved` for every renderer: an input, set by the scenario step.
    public static bool Moved = true;

    public static ClipState Of(NObj renderer) => States.GetOrCreateValue(renderer);

    public static ClipState Of(CanvasRenderer renderer) => Of(World.Get<NObj>(Icalls.Ptr(renderer)));

    /// GetComponentsInChildren's list form: depth first, the object's own first; an inactive object is skipped with its subtree unless asked for.
    internal static Array FillFromChildren(NGameObject g, Type type, bool includeInactive, object resultList)
    {
        var list = (System.Collections.IList)resultList;
        list.Clear();
        void Visit(NTransform t)
        {
            if (!includeInactive && !t.Go.ActiveInHierarchy) return;
            foreach (var c in t.Go.Components.Where(c => type.IsInstanceOfType(c.Managed))) list.Add(c.Managed);
            foreach (var child in t.Children) Visit(child);
        }
        Visit(g.Transform);
        return null;
    }
}

public static unsafe partial class Icalls
{
    static ClipState Clip(IntPtr self) => Clips.Of(World.Get<NObj>(self));

    public static void UnityEngine_CanvasRenderer__EnableRectClipping_Injected(IntPtr self, ref Rect rect)
    {
        var state = Clip(self);
        (state.Enabled, state.Rect, state.Calls) = (true, rect, state.Calls + 1);
    }

    public static void UnityEngine_CanvasRenderer__DisableRectClipping_Injected(IntPtr self)
    {
        var state = Clip(self);
        (state.Enabled, state.Calls) = (false, state.Calls + 1);
    }

    public static bool UnityEngine_CanvasRenderer__get_hasRectClipping_Injected(IntPtr self) => Clip(self).Enabled;

    public static void UnityEngine_CanvasRenderer__get_clippingSoftness_Injected(IntPtr self, out Vector2 ret) => ret = Clip(self).Softness;

    public static void UnityEngine_CanvasRenderer__set_clippingSoftness_Injected(IntPtr self, ref Vector2 value) => Clip(self).Softness = value;

    public static bool UnityEngine_CanvasRenderer__get_hasMoved_Injected(IntPtr self) => Clips.Moved;

    /// The outermost Canvas above (or on) the object; every Canvas counts, enabled or not.
    public static IntPtr UnityEngine_Canvas__get_rootCanvas_Injected(IntPtr self)
    {
        NComponent root = null;
        for (var t = World.Get<NComponent>(self).Go.Transform; t is not null; t = t.Parent)
            root = t.Go.Components.FirstOrDefault(c => c.Managed is Canvas) ?? root;
        return World.HandleOf(root);
    }

    /// The world-to-local matrix applied as an affine map (no rotation in this world).
    public static void UnityEngine_Transform__InverseTransformPoint_Injected(IntPtr self, ref Vector3 position, out Vector3 ret)
    {
        var m = Space.WorldToLocal(T(self));
        ret = new Vector3(m.m00 * position.x + m.m03, m.m11 * position.y + m.m13, position.z);
    }
}
