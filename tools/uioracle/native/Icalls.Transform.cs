using UnityEngine;

namespace UiNative;

public static unsafe partial class Icalls
{
    static NTransform T(IntPtr self) => World.Get<NTransform>(self);

    public static IntPtr UnityEngine_Transform__GetParent_Injected(IntPtr self) => World.HandleOf(T(self).Parent);

    public static void UnityEngine_Transform__SetParent_Injected(IntPtr self, IntPtr parent, bool worldPositionStays)
    {
        if (worldPositionStays) throw Missing("Transform.SetParent(worldPositionStays: true)");
        Hierarchy.SetParent(T(self), parent == IntPtr.Zero ? null : T(parent));
    }

    public static void UnityEngine_Transform__SetSiblingIndex_Injected(IntPtr self, int index) => Hierarchy.SetSiblingIndex(T(self), index);

    public static void UnityEngine_Transform__SetAsFirstSibling_Injected(IntPtr self) => Hierarchy.SetSiblingIndex(T(self), 0);

    public static void UnityEngine_Transform__SetAsLastSibling_Injected(IntPtr self) => Hierarchy.SetSiblingIndex(T(self), int.MaxValue);

    public static int UnityEngine_Transform__GetSiblingIndex_Injected(IntPtr self) => T(self).Parent is { } p ? p.Children.IndexOf(T(self)) : 0;

    public static int UnityEngine_Transform__get_childCount_Injected(IntPtr self) => T(self).Children.Count;

    public static IntPtr UnityEngine_Transform__GetChild_Injected(IntPtr self, int index) => World.HandleOf(T(self).Children[index]);

    /// A direct child by name; a path (`a/b`) is not modelled.
    public static IntPtr UnityEngine_Transform__FindRelativeTransformWithPath_Injected__raw(IntPtr transform, IntPtr path, bool isActiveOnly)
    {
        string name = TmpWorld.In(path);
        if (name.Contains('/')) throw Missing("Transform.Find(path)");
        return World.HandleOf(T(transform).Children.FirstOrDefault(c => TmpWorld.Name(c.Go.Ptr) == name));
    }

    public static void UnityEngine_Transform__get_localScale_Injected(IntPtr self, out Vector3 ret) => ret = T(self).LocalScale;

    public static void UnityEngine_Transform__set_localScale_Injected(IntPtr self, ref Vector3 value) => T(self).LocalScale = value;

    public static void UnityEngine_Transform__get_localPosition_Injected(IntPtr self, out Vector3 ret) => ret = Space.LocalPosition(T(self));

    public static void UnityEngine_Transform__set_localPosition_Injected(IntPtr self, ref Vector3 value) => Space.SetLocalPosition(T(self), value);

    public static void UnityEngine_Transform__get_localToWorldMatrix_Injected(IntPtr self, out Matrix4x4 ret) => ret = Space.LocalToWorld(T(self));

    public static void UnityEngine_Transform__get_worldToLocalMatrix_Injected(IntPtr self, out Matrix4x4 ret) => ret = Space.WorldToLocal(T(self));

    public static void UnityEngine_Transform__get_localRotation_Injected(IntPtr self, out Quaternion ret) => ret = T(self).LocalRotation;

    public static void UnityEngine_Transform__set_localRotation_Injected(IntPtr self, ref Quaternion value) => T(self).LocalRotation = value;

    public static void UnityEngine_RectTransform__get_rect_Injected(IntPtr self, out Rect ret) => ret = T(self).Rect;

    public static void UnityEngine_RectTransform__get_anchorMin_Injected(IntPtr self, out Vector2 ret) => ret = T(self).AnchorMin;

    public static void UnityEngine_RectTransform__set_anchorMin_Injected(IntPtr self, ref Vector2 value)
    {
        World.Trace?.Invoke(T(self).Go.Managed, "anchorMin", value);
        T(self).AnchorMin = value;
        RectModel.Update(T(self));
    }

    public static void UnityEngine_RectTransform__get_anchorMax_Injected(IntPtr self, out Vector2 ret) => ret = T(self).AnchorMax;

    public static void UnityEngine_RectTransform__set_anchorMax_Injected(IntPtr self, ref Vector2 value)
    {
        World.Trace?.Invoke(T(self).Go.Managed, "anchorMax", value);
        T(self).AnchorMax = value;
        RectModel.Update(T(self));
    }

    public static void UnityEngine_RectTransform__get_anchoredPosition_Injected(IntPtr self, out Vector2 ret) => ret = T(self).AnchoredPosition;

    public static void UnityEngine_RectTransform__set_anchoredPosition_Injected(IntPtr self, ref Vector2 value) => T(self).AnchoredPosition = value;

    public static void UnityEngine_RectTransform__get_sizeDelta_Injected(IntPtr self, out Vector2 ret) => ret = T(self).SizeDelta;

    public static void UnityEngine_RectTransform__set_sizeDelta_Injected(IntPtr self, ref Vector2 value)
    {
        World.Trace?.Invoke(T(self).Go.Managed, "sizeDelta", value);
        T(self).SizeDelta = value;
        RectModel.Update(T(self));
    }

    public static void UnityEngine_RectTransform__get_pivot_Injected(IntPtr self, out Vector2 ret) => ret = T(self).Pivot;

    public static void UnityEngine_RectTransform__set_pivot_Injected(IntPtr self, ref Vector2 value)
    {
        T(self).Pivot = value;
        RectModel.Update(T(self));
    }

    public static bool UnityEngine_RectTransform__get_sendChildDimensionsChange_Injected(IntPtr self) => T(self).SendChildDimensionsChange;

    public static void UnityEngine_RectTransform__set_sendChildDimensionsChange_Injected(IntPtr self, bool value) => T(self).SendChildDimensionsChange = value;

    public static void UnityEngine_RectTransform__ForceUpdateRectTransforms_Injected(IntPtr self) { }
}

/// <summary>Native RectTransform: the rect from anchors, sizeDelta, pivot and the parent's rect, and who hears about a change.</summary>
public static class RectModel
{
    public static Rect Compute(NTransform t)
    {
        float pw = t.Parent is null ? 0f : t.Parent.Rect.width;
        float ph = t.Parent is null ? 0f : t.Parent.Rect.height;
        float w = t.SizeDelta.x + pw * (t.AnchorMax.x - t.AnchorMin.x);
        float h = t.SizeDelta.y + ph * (t.AnchorMax.y - t.AnchorMin.y);
        return new Rect((0f - t.Pivot.x) * w, (0f - t.Pivot.y) * h, w, h);
    }

    static bool SameBits(Rect a, Rect b) => Bits(a.x) == Bits(b.x) && Bits(a.y) == Bits(b.y) && Bits(a.width) == Bits(b.width) && Bits(a.height) == Bits(b.height);

    static uint Bits(float v) => BitConverter.SingleToUInt32Bits(v);

    /// Synchronous, inside the setter: the object's own components, then its parent (if it asked), then the children.
    public static void Update(NTransform t)
    {
        var old = t.Rect;
        t.Rect = Compute(t);
        // Bit comparison: with `!=` a NaN rect would count as changed forever and a fitter answering it would never return.
        if (SameBits(old, t.Rect)) return;
        if (t.Go.Live && t.Go.ActiveInHierarchy)
        {
            foreach (var c in t.Go.Components.ToArray())
                if (c.Awake) World.Send(c, "OnRectTransformDimensionsChange");
            if (t.Parent is { SendChildDimensionsChange: true } p)
            {
                foreach (var c in p.Go.Components.ToArray())
                    if (c.Awake) World.Send(c, "OnChildRectTransformDimensionsChange");
            }
        }
        foreach (var c in t.Children.ToArray()) Update(c);
    }
}
