using UnityEngine;

namespace UiNative;

/// <summary>
/// Where a RectTransform sits: localPosition from anchoredPosition, and world matrices of translation and
/// scale only (no rotation; z is stored, never used). OUR model (docs/client/UI-PORT.md § Native model);
/// rsf-ugui/src/space.rs mirrors it operation for operation.
/// </summary>
public static class Space
{
    /// The point of the parent's rect that anchoredPosition is measured from.
    public static Vector2 AnchorReference(NTransform t)
    {
        var p = t.Parent is null ? default : t.Parent.Rect;
        return new Vector2(
            p.x + p.width * (t.AnchorMin.x + (t.AnchorMax.x - t.AnchorMin.x) * t.Pivot.x),
            p.y + p.height * (t.AnchorMin.y + (t.AnchorMax.y - t.AnchorMin.y) * t.Pivot.y));
    }

    public static Vector3 LocalPosition(NTransform t)
    {
        var at = AnchorReference(t);
        return new Vector3(t.AnchoredPosition.x + at.x, t.AnchoredPosition.y + at.y, t.LocalPosition.z);
    }

    public static void SetLocalPosition(NTransform t, Vector3 value)
    {
        var at = AnchorReference(t);
        t.AnchoredPosition = new Vector2(value.x - at.x, value.y - at.y);
        t.LocalPosition = new Vector3(0f, 0f, value.z);
    }

    static (Vector2 Position, Vector2 Scale) World(NTransform t)
    {
        if (t is null) return (default, new Vector2(1f, 1f));
        var (position, scale) = World(t.Parent);
        var local = LocalPosition(t);
        return (new Vector2(position.x + scale.x * local.x, position.y + scale.y * local.y), new Vector2(scale.x * t.LocalScale.x, scale.y * t.LocalScale.y));
    }

    public static Matrix4x4 LocalToWorld(NTransform t)
    {
        var (position, scale) = World(t);
        return new Matrix4x4 { m00 = scale.x, m11 = scale.y, m22 = 1f, m33 = 1f, m03 = position.x, m13 = position.y };
    }

    public static Matrix4x4 WorldToLocal(NTransform t)
    {
        var (position, scale) = World(t);
        return new Matrix4x4 { m00 = 1f / scale.x, m11 = 1f / scale.y, m22 = 1f, m33 = 1f, m03 = -position.x / scale.x, m13 = -position.y / scale.y };
    }
}
