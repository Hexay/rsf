using UnityEngine;

namespace UiNative;

/// <summary>What the EventSystem, navigation and the drag handlers reach natively. OUR model (UI-PORT.md § Native model).</summary>
public static unsafe partial class Icalls
{
    /// The name is dropped: only log messages read it.
    public static void UnityEngine_Object__ToString_Injected(IntPtr self) { }

    /// No rotation in this world.
    public static void UnityEngine_Transform__get_rotation_Injected(IntPtr self, out Quaternion ret) => ret = Quaternion.identity;

    public static void UnityEngine_Quaternion__Internal_Inverse_Injected(ref Quaternion rotation, out Quaternion ret)
    {
        if (rotation != Quaternion.identity) throw Missing("Quaternion.Inverse of a rotation");
        ret = Quaternion.identity;
    }

    /// The world is flat: z = 0.
    public static void UnityEngine_Transform__get_position_Injected(IntPtr self, out Vector3 ret)
    {
        var m = Space.LocalToWorld(T(self));
        ret = new Vector3(m.m03, m.m13, 0f);
    }

    /// Windowed: MultipleDisplayUtilities then hands a pointer position back as it came.
    public static bool UnityEngine_Screen__get_fullScreen() => false;

    /// Camera-less (an overlay canvas): the screen point is a world point, inside by Rect.Contains of its InverseTransformPoint; no rect, not inside.
    public static bool UnityEngine_RectTransformUtility__PointInRectangle_Injected(ref Vector2 screenPoint, IntPtr rect, IntPtr cam, ref Vector4 offset)
    {
        if (cam != IntPtr.Zero || offset != Vector4.zero) throw Missing("RectTransformUtility.PointInRectangle with a camera or an offset");
        if (rect == IntPtr.Zero) return false;
        var m = Space.WorldToLocal(T(rect));
        return T(rect).Rect.Contains(new Vector2(m.m00 * screenPoint.x + m.m03, m.m11 * screenPoint.y + m.m13));
    }

    /// The local-to-world matrix applied as an affine map (translation and scale).
    public static void UnityEngine_Transform__TransformPoint_Injected(IntPtr self, ref Vector3 position, out Vector3 ret)
    {
        var m = Space.LocalToWorld(T(self));
        ret = new Vector3(m.m00 * position.x + m.m03, m.m11 * position.y + m.m13, position.z);
    }
}
