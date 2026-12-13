using UnityEngine;

namespace UiNative;

/// <summary>What FlexGraphicTransform's matrix reaches natively. OUR model (UI-PORT.md § Native model).</summary>
public static unsafe partial class Icalls
{
    /// Only the zero rotation: the player's sin / cos are not this runtime's.
    public static void UnityEngine_Quaternion__Internal_FromEulerRad_Injected(ref Vector3 euler, out Quaternion ret)
    {
        if (euler.x != 0f || euler.y != 0f || euler.z != 0f) throw Missing("Quaternion.Euler of a rotation");
        ret = new Quaternion(0f, 0f, 0f, 1f);
    }

    /// The statement order of crates/rsf-unity `unity::matrix::trs`.
    public static void UnityEngine_Matrix4x4__Internal_TRS_Injected(ref Vector3 pos, ref Quaternion q, ref Vector3 s, out Matrix4x4 ret)
    {
        float x = q.x * 2f, y = q.y * 2f, z = q.z * 2f;
        float xx = q.x * x, yy = q.y * y, zz = q.z * z;
        float xy = q.x * y, xz = q.x * z, yz = q.y * z;
        float wx = q.w * x, wy = q.w * y, wz = q.w * z;
        ret = new Matrix4x4
        {
            m00 = (1f - (yy + zz)) * s.x, m01 = (xy - wz) * s.y, m02 = (xz + wy) * s.z, m03 = pos.x,
            m10 = (xy + wz) * s.x, m11 = (1f - (xx + zz)) * s.y, m12 = (yz - wx) * s.z, m13 = pos.y,
            m20 = (xz - wy) * s.x, m21 = (yz + wx) * s.y, m22 = (1f - (xx + yy)) * s.z, m23 = pos.z,
            m33 = 1f,
        };
    }

    /// Only a translation's inverse: the translation negated.
    public static void UnityEngine_Matrix4x4__Internal_Inverse_Injected(ref Matrix4x4 m, out Matrix4x4 ret)
    {
        var linear = m;
        linear.m03 = linear.m13 = linear.m23 = 0f;
        for (int i = 0; i < 16; i++)
        {
            if (linear[i] != (i % 5 == 0 ? 1f : 0f)) throw Missing("Matrix4x4.inverse of more than a translation");
        }
        ret = new Matrix4x4 { m00 = 1f, m11 = 1f, m22 = 1f, m33 = 1f, m03 = -m.m03, m13 = -m.m13, m23 = -m.m23 };
    }
}
