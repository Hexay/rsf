using UnityEngine;

namespace Rsf.Truth
{
    internal static partial class MathOracle
    {
        /// <summary>Round 6 (fix-unity2): Vector3/Vector2 helpers, Transform.Rotate, Perlin/SmoothStep,
        /// Quaternion RotateTowards/unclamped interpolation, Matrix4x4 TRS/rotation/products/equality and
        /// BoundsEx.Transform. Matrices are 16 floats row-major (`m[r, c]`). Appended after <see cref="AiOps"/>
        /// so every earlier op keeps its inputs.</summary>
        private static void GeometryOps(MathInputs g)
        {
            Op("v_lerp", 400, i => { var a = Pos(g, i); return F(a, i % 2 == 0 ? Pos(g, i / 2) : a + g.Vec(i / 2), i % 5 == 4 ? g.U(-2, 3) : g.T(i / 3)); },
                a => F(Vector3.Lerp(V(a, 0), V(a, 3), a[6]), Vector3.LerpUnclamped(V(a, 0), V(a, 3), a[6])));
            Op("f_lerp_unclamped", 200, i => F(g.Angle(i), g.Angle(i / 6), i % 2 == 0 ? g.U(-2, 3) : g.T(i / 3)), a => F(Mathf.LerpUnclamped(a[0], a[1], a[2])));
            Op("clamp_magnitude", 400, i =>
                {
                    var v = i % 2 == 0 ? g.Vec(i) : Pos(g, i);
                    return F(v, i % 3 == 0 ? MaxDelta(g, i / 3) : v.magnitude * g.U(0.3f, 1.5f));
                },
                a => F(Vector3.ClampMagnitude(V(a, 0), a[3])));
            Op("project_on_plane", 400, i => F(i % 2 == 0 ? g.Vec(i) : Pos(g, i), g.Vec(i / 2)), a => F(Vector3.ProjectOnPlane(V(a, 0), V(a, 3))));
            Op("distance_2d", 300, i => { var v = Pos(g, i); return F(v, i % 2 == 0 ? Pos(g, i / 2) : v + g.Vec(i / 2)); },
                a => F(Vector3Ex.Distance2D(V(a, 0), V(a, 3))));
            Op("v2_reflect", 300, i =>
                {
                    var d = g.Vec(i);
                    var n = i % 3 == 0 ? new Vector2(g.U(-2, 2), g.U(-2, 2)) : new Vector2(g.U(-1, 1), g.U(-1, 1)).normalized;
                    return F(d.x, d.z, n.x, n.y);
                },
                a => { var r = Vector2.Reflect(new Vector2(a[0], a[1]), new Vector2(a[2], a[3])); return F(r.x, r.y); });
            Op("perlin", 400, i => F(PerlinIn(g, i), PerlinIn(g, i / 2)), a => F(Mathf.PerlinNoise(a[0], a[1])));
            Op("smooth_step", 300, i => F(g.Angle(i), g.Angle(i / 6), i % 4 == 0 ? g.U(-1, 2) : g.T(i / 3)), a => F(Mathf.SmoothStep(a[0], a[1], a[2])));
            Op("q_rotate_towards", 500, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q), i % 7 == 0 ? MaxDelta(g, i / 7) : g.U(0, 90)); },
                a => F(Quaternion.RotateTowards(Q(a, 0), Q(a, 4), a[8])));
            Op("q_unclamped", 500, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q), i % 3 == 0 ? g.U(-1, 2) : g.T(i / 3)); },
                a => F(Quaternion.SlerpUnclamped(Q(a, 0), Q(a, 4), a[8]), Quaternion.LerpUnclamped(Q(a, 0), Q(a, 4), a[8])));
            Op("v_slerp", 400, i => { var v = g.Vec(i); return F(v, Near(g, i / 8, v), i % 3 == 0 ? g.U(-1, 2) : g.T(i / 3)); },
                a => F(Vector3.Slerp(V(a, 0), V(a, 3), a[6]), Vector3.SlerpUnclamped(V(a, 0), V(a, 3), a[6])));
            Op("v_smooth_damp", 300,
                i => { var v = Pos(g, i); return F(v, v + g.Vec(i / 2) * g.U(0, 5), g.Vec(i / 3), i % 9 == 0 ? g.Pow10(-6, -3) : g.U(0.05f, 2), i % 5 == 0 ? float.PositiveInfinity : g.U(0, 40), Dt(g, i / 3)); },
                a => { var vel = V(a, 6); var r = Vector3.SmoothDamp(V(a, 0), V(a, 3), ref vel, a[9], a[10], a[11]); return F(r, vel); });
            TransformRotate(g);
            Op("m_trs", 400, i => F(Pos(g, i), g.Quat(i / 2), i % 11 == 0 ? Vector3.zero : Scale(g, i, 0)),
                a => { var m = Matrix4x4.TRS(V(a, 0), Q(a, 3), V(a, 7)); return Cat(MF(m), F(m.rotation)); });
            Op("m_mul_m", 400, i => Cat(MF(Trs(g, i)), MF(i % 4 == 3 ? Raw(g) : Trs(g, i / 2))),
                a => { var m = M(a, 0) * M(a, 16); return Cat(MF(m), F(m.rotation)); });
            Op("m_eq", 300, i =>
                {
                    var m = Trs(g, i);
                    var n = m;
                    if (i % 4 == 1) n[g.I(16)] += g.Pow10(-7, -3);
                    if (i % 4 == 2) n = Trs(g, i / 2);
                    if (i % 8 == 3) n[g.I(16)] = float.NaN;
                    return Cat(MF(m), MF(n));
                },
                a => F(B(M(a, 0) == M(a, 16))));
            Op("m_mul_v4", 300, i => Cat(MF(i % 3 == 0 ? Raw(g) : Trs(g, i)), F(Pos(g, i / 2), i % 2 == 0 ? 1f : g.U(-2, 2))),
                a => { var r = M(a, 0) * new Vector4(a[16], a[17], a[18], a[19]); return F(r.x, r.y, r.z, r.w); });
            Op("bounds_transform", 300, i => Cat(F(Pos(g, i), new Vector3(g.U(0, 5), g.U(0, 5), g.U(0, 5))), MF(i % 5 == 0 ? Raw(g) : Trs(g, i / 2))),
                a =>
                {
                    var b = new Bounds { center = V(a, 0), extents = V(a, 3) }.Transform(M(a, 6));
                    return F(b.center, b.extents);
                });
            Op("m_multiply_point", 300, i => Cat(MF(i % 3 == 0 ? Raw(g) : Trs(g, i)), F(Pos(g, i / 2))), a => F(M(a, 0).MultiplyPoint(V(a, 16))));
        }

        /// <summary>Transform.Rotate(axis, angle, Space) on a root and on its child: (root Self, root World)
        /// world rotations, then (child Self, child World) local rotations, each from the input pose.</summary>
        private static void TransformRotate(MathInputs g)
        {
            var root = new GameObject("rsf-math-rotate-root").transform;
            var child = new GameObject("rsf-math-rotate-child").transform;
            child.SetParent(root, false);
            try
            {
                Op("t_rotate", 400,
                    i => F(g.Quat(i), g.Quat(i / 9), i % 3 == 2 ? g.Vec(i / 3) : Vector3.up, i % 4 == 0 ? g.Angle(i / 4) : g.U(-30, 30) * Dt(g, i / 2)),
                    a =>
                    {
                        Quaternion Run(Transform t, Space s, bool local)
                        {
                            root.rotation = Q(a, 0);
                            child.localRotation = Q(a, 4);
                            t.Rotate(V(a, 8), a[11], s);
                            return local ? t.localRotation : t.rotation;
                        }
                        return F(Run(root, Space.Self, false), Run(root, Space.World, false), Run(child, Space.Self, true), Run(child, Space.World, true));
                    });
            }
            finally
            {
                UnityEngine.Object.DestroyImmediate(root.gameObject);
            }
        }

        private static float PerlinIn(MathInputs g, int i)
        {
            switch (i % 5)
            {
                case 0: return g.U(-10, 10);
                case 1: return g.U(-3000, 3000);
                case 2: return g.I(600) - 300;
                case 3: return g.Pow10(-8, 6);
                default: return g.U(0, 1);
            }
        }

        private static Matrix4x4 Trs(MathInputs g, int i) => Matrix4x4.TRS(Pos(g, i), g.Quat(i), Scale(g, i, 1));

        private static Matrix4x4 Raw(MathInputs g)
        {
            var m = new Matrix4x4();
            for (var k = 0; k < 16; k++) m[k] = g.U(-3, 3);
            return m;
        }

        private static Matrix4x4 M(float[] a, int at)
        {
            var m = new Matrix4x4();
            for (var r = 0; r < 4; r++)
            for (var c = 0; c < 4; c++)
                m[r, c] = a[at + r * 4 + c];
            return m;
        }

        private static float[] MF(Matrix4x4 m)
        {
            var r = new float[16];
            for (var k = 0; k < 16; k++) r[k] = m[k / 4, k % 4];
            return r;
        }
    }
}
