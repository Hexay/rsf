using System;

namespace UnityEngine
{
    /// Unity's native quaternion helpers in managed code. Euler order is Unity's: Z, then X, then Y.
    public partial struct Quaternion
    {
        static Quaternion Axis(float x, float y, float z, float half) =>
            new(x * MathF.Sin(half), y * MathF.Sin(half), z * MathF.Sin(half), MathF.Cos(half));

        static Quaternion Normalized(Quaternion q)
        {
            float m = MathF.Sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w);
            return m < 1e-6f ? identity : new(q.x / m, q.y / m, q.z / m, q.w / m);
        }

        public static void Internal_FromEulerRad_Injected(in Vector3 euler, out Quaternion ret) =>
            ret = Axis(0f, 1f, 0f, euler.y * 0.5f) * Axis(1f, 0f, 0f, euler.x * 0.5f) * Axis(0f, 0f, 1f, euler.z * 0.5f);

        public static void Internal_ToEulerRad_Injected(in Quaternion rotation, out Vector3 ret)
        {
            var q = rotation;
            float m12 = 2f * (q.y * q.z - q.w * q.x);
            if (MathF.Abs(m12) < 0.999999f)
            {
                ret = new Vector3(MathF.Asin(-m12),
                    MathF.Atan2(2f * (q.x * q.z + q.w * q.y), 1f - 2f * (q.x * q.x + q.y * q.y)),
                    MathF.Atan2(2f * (q.x * q.y + q.w * q.z), 1f - 2f * (q.x * q.x + q.z * q.z)));
                return;
            }
            // Gimbal lock: z folds into y.
            ret = new Vector3(-MathF.CopySign(MathF.PI / 2f, m12),
                MathF.Atan2(-2f * (q.x * q.z - q.w * q.y), 1f - 2f * (q.y * q.y + q.z * q.z)), 0f);
        }

        public static void Internal_AngleAxis_Injected(float angle, in Vector3 axis, out Quaternion ret)
        {
            var n = axis.normalized;
            ret = n.sqrMagnitude == 0f ? identity : Axis(n.x, n.y, n.z, angle * (MathF.PI / 360f));
        }

        public static void Internal_ToAxisAngleRad(in Quaternion q, out Vector3 axis, out float angle)
        {
            var n = Normalized(q);
            angle = 2f * MathF.Acos(Math.Clamp(n.w, -1f, 1f));
            float s = MathF.Sqrt(1f - n.w * n.w);
            axis = s < 1e-6f ? new Vector3(1f, 0f, 0f) : new Vector3(n.x / s, n.y / s, n.z / s);
        }

        public static void Internal_Inverse_Injected(in Quaternion rotation, out Quaternion ret)
        {
            var q = rotation;
            float d = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
            ret = d == 0f ? identity : new(-q.x / d, -q.y / d, -q.z / d, q.w / d);
        }

        public static void Internal_FromToRotation_Injected(in Vector3 fromDirection, in Vector3 toDirection, out Quaternion ret)
        {
            Vector3 a = fromDirection.normalized, b = toDirection.normalized;
            float d = Vector3.Dot(a, b);
            if (d < -0.999999f)
            {
                var axis = Vector3.Cross(Vector3.right, a);
                if (axis.sqrMagnitude < 1e-6f) axis = Vector3.Cross(Vector3.up, a);
                axis = axis.normalized;
                ret = new(axis.x, axis.y, axis.z, 0f);
                return;
            }
            var c = Vector3.Cross(a, b);
            ret = Normalized(new(c.x, c.y, c.z, 1f + d));
        }

        public static void Internal_LookRotation_Injected(in Vector3 forward, in Vector3 upwards, out Quaternion ret)
        {
            var f = forward.normalized;
            var r = Vector3.Cross(upwards, f).normalized;
            if (f.sqrMagnitude == 0f || r.sqrMagnitude == 0f)
            {
                Internal_FromToRotation_Injected(Vector3.forward, f.sqrMagnitude == 0f ? Vector3.forward : f, out ret);
                return;
            }
            var u = Vector3.Cross(f, r);
            float tr = r.x + u.y + f.z;
            if (tr > 0f)
            {
                float s = MathF.Sqrt(tr + 1f) * 2f;
                ret = new((u.z - f.y) / s, (f.x - r.z) / s, (r.y - u.x) / s, 0.25f * s);
            }
            else if (r.x > u.y && r.x > f.z)
            {
                float s = MathF.Sqrt(1f + r.x - u.y - f.z) * 2f;
                ret = new(0.25f * s, (u.x + r.y) / s, (f.x + r.z) / s, (u.z - f.y) / s);
            }
            else if (u.y > f.z)
            {
                float s = MathF.Sqrt(1f + u.y - r.x - f.z) * 2f;
                ret = new((u.x + r.y) / s, 0.25f * s, (f.y + u.z) / s, (f.x - r.z) / s);
            }
            else
            {
                float s = MathF.Sqrt(1f + f.z - r.x - u.y) * 2f;
                ret = new((f.x + r.z) / s, (f.y + u.z) / s, 0.25f * s, (r.y - u.x) / s);
            }
        }

        public static void Internal_Slerp_Injected(in Quaternion a, in Quaternion b, float t, out Quaternion ret) =>
            Internal_SlerpUnclamped_Injected(a, b, Math.Clamp(t, 0f, 1f), out ret);

        public static void Internal_SlerpUnclamped_Injected(in Quaternion a, in Quaternion b, float t, out Quaternion ret)
        {
            var e = b;
            float d = a.x * e.x + a.y * e.y + a.z * e.z + a.w * e.w;
            if (d < 0f) { e = new(-e.x, -e.y, -e.z, -e.w); d = -d; }
            if (d > 0.9995f)
            {
                Internal_LerpUnclamped_Injected(a, e, t, out ret);
                return;
            }
            float th = MathF.Acos(d), s = MathF.Sin(th);
            float wa = MathF.Sin((1f - t) * th) / s, wb = MathF.Sin(t * th) / s;
            ret = new(a.x * wa + e.x * wb, a.y * wa + e.y * wb, a.z * wa + e.z * wb, a.w * wa + e.w * wb);
        }

        public static void Internal_Lerp_Injected(in Quaternion a, in Quaternion b, float t, out Quaternion ret) =>
            Internal_LerpUnclamped_Injected(a, b, Math.Clamp(t, 0f, 1f), out ret);

        public static void Internal_LerpUnclamped_Injected(in Quaternion a, in Quaternion b, float t, out Quaternion ret)
        {
            float k = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w < 0f ? -t : t, j = 1f - t;
            ret = Normalized(new(a.x * j + b.x * k, a.y * j + b.y * k, a.z * j + b.z * k, a.w * j + b.w * k));
        }
    }
}
