using System;
using System.Globalization;
using System.Reflection;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// unitymath.json: Unity's Quaternion/Vector3/Mathf/Transform ops (native and managed) evaluated
    /// on <see cref="MathInputs"/>. Each op's rows are <c>[inputs…, outputs…]</c> as f32 bit
    /// patterns (bools as 0f/1f); checked in as crates/rsf-unity/src/unity_math_cal.json.
    /// </summary>
    internal static partial class MathOracle
    {
        private const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
        private static readonly MethodInfo ToEulerRad = typeof(Quaternion).GetMethod("Internal_ToEulerRad", Any);
        private static readonly MethodInfo FromEulerRad = typeof(Quaternion).GetMethod("Internal_FromEulerRad", Any);

        private static readonly string[] Guns =
        {
            "assets/content/vehicles/siegeweapons/ballista/ballistagun.static.entity.prefab",
            "assets/prefabs/deployable/boatbuilding/cannon/cannon.land.static.prefab",
            "assets/prefabs/deployable/mortar/mortar.entity.prefab",
        };

        private static StringBuilder _sb;
        private static int _rows;

        public static void Dump(Out o)
        {
            _sb = new StringBuilder("{\"build\":\"").Append(Environment.GetEnvironmentVariable("RSF_TRUTH_BUILD")).Append("\",\"ops\":{");
            _rows = 0;
            var g = new MathInputs();
            Op("epsilon", 1, i => F(), _ => F(Mathf.Epsilon));
            Op("look_rotation", 900, i => { var f = g.Vec(i); return F(f, g.Up(i / 8, f)); }, a => F(Quaternion.LookRotation(V(a, 0), V(a, 3))));
            Op("to_euler_rad", 500, i => F(g.Quat(i)), a => F((Vector3)ToEulerRad.Invoke(null, new object[] { Q(a, 0) })));
            Op("euler_angles", 900, i => F(g.Quat(i)), a => F(Q(a, 0).eulerAngles));
            Op("euler_vec", 700, i => F(g.Angle(i), g.Angle(i / 6), g.Angle(i / 36)), a => F(Quaternion.Euler(V(a, 0))));
            Op("euler_xyz", 200, i => F(g.Angle(i), g.Angle(i / 6), g.Angle(i / 36)), a => F(Quaternion.Euler(a[0], a[1], a[2])));
            Op("from_euler_rad", 300, i => F(g.U(-7, 7), g.U(-7, 7), g.U(-7, 7)), a => F((Quaternion)FromEulerRad.Invoke(null, new object[] { V(a, 0) })));
            Op("q_mul_v", 400, i => F(g.Quat(i), g.Vec(i / 9)), a => F(Q(a, 0) * V(a, 4)));
            Op("q_mul_q", 400, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q)); }, a => F(Q(a, 0) * Q(a, 4)));
            Op("q_lerp", 500, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q), g.T(i / 3)); }, a => F(Quaternion.Lerp(Q(a, 0), Q(a, 4), a[8])));
            Op("q_slerp", 600, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q), g.T(i / 3)); }, a => F(Quaternion.Slerp(Q(a, 0), Q(a, 4), a[8])));
            Op("q_angle", 400, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q)); }, a => F(Quaternion.Angle(Q(a, 0), Q(a, 4))));
            Op("q_eq", 300, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q)); }, a => F(B(Q(a, 0) == Q(a, 4))));
            Op("q_inverse", 200, i => F(g.Quat(i)), a => F(Quaternion.Inverse(Q(a, 0))));
            Op("q_normalized", 200, i => F(g.Quat(i)), a => F(Q(a, 0).normalized));
            Op("mathx_lerp", 400, i => { var q = g.Quat(i); return F(q, g.Pair(i / 9, q), 50f, Dt(g, i / 3)); }, a => F(Mathx.Lerp(Q(a, 0), Q(a, 4), a[8], a[9])));
            Op("pow", 200, i => F(2f, -50f * Dt(g, i)), a => F(Mathf.Pow(a[0], a[1])));
            Op("v_angle", 500, i => { var v = g.Vec(i); return F(v, Near(g, i / 8, v)); }, a => F(Vector3.Angle(V(a, 0), V(a, 3))));
            Op("v_normalized", 400, i => F(g.Vec(i)), a => F(V(a, 0).normalized));
            Op("v_magnitude", 200, i => F(g.Vec(i)), a => F(V(a, 0).magnitude));
            Op("v_eq", 200, i => { var v = g.Vec(i); return F(v, v + g.Dir() * g.U(0, 2e-5f)); }, a => F(B(V(a, 0) == V(a, 3))));
            Op("delta_angle", 500, i => F(g.Angle(i), g.Angle(i / 6)), a => F(Mathf.DeltaAngle(a[0], a[1])));
            Op("lerp_angle", 200, i => F(g.Angle(i), g.Angle(i / 6), g.T(i / 36)), a => F(Mathf.LerpAngle(a[0], a[1], a[2])));
            Op("repeat", 300, i => F(g.Angle(i), i % 3 == 0 ? 360f : g.U(0.1f, 400)), a => F(Mathf.Repeat(a[0], a[1])));
            Op("approximately", 300, i => { var x = g.Angle(i) * g.U(-1, 1); return F(x, x * (1 + g.Pow10(-8, -4)) + g.Pow10(-46, -40)); }, a => F(B(Mathf.Approximately(a[0], a[1]))));
            Op("clamp", 100, i => F(g.Angle(i), g.U(-60, 0), g.U(0, 60)), a => F(Mathf.Clamp(a[0], a[1], a[2])));
            Transforms(g);
            try { GunOps(g); }
            catch (Exception ex) { Debug.LogWarning("[rsf-truth] unitymath gun ops: " + ex); }
            LossyScale(g);
            SetPosition(g);
            AiOps(g);
            GeometryOps(g);
            _sb.Length--;
            o.WriteText("unitymath.json", _sb.Append("}}\n").ToString(), _rows);
        }

        /// <summary>A root and a child: composed world pose, Inverse/TransformDirection, and the
        /// child's `rotation` setter (TryRotate's write) read back as local and world.</summary>
        private static void Transforms(MathInputs g)
        {
            var root = new GameObject("rsf-math-root").transform;
            var child = new GameObject("rsf-math-child").transform;
            child.SetParent(root, false);
            try
            {
                Op("transform", 250,
                    i => F(g.Quat(i), new Vector3(g.U(-2000, 2000), g.U(-50, 400), g.U(-2000, 2000)), g.Quat(i / 9),
                        new Vector3(g.U(-2, 2), g.U(-2, 2), g.U(-2, 2)), g.Vec(i / 3), g.Quat(i / 7)),
                    a =>
                    {
                        root.rotation = Q(a, 0);
                        root.position = V(a, 4);
                        child.localPosition = V(a, 11);
                        child.localRotation = Q(a, 7);
                        var r = F(root.rotation, child.localRotation, child.rotation, child.position,
                            root.InverseTransformDirection(V(a, 14)), root.TransformDirection(V(a, 14)),
                            child.InverseTransformDirection(V(a, 14)));
                        child.rotation = Q(a, 17);
                        return Cat(r, F(child.localRotation, child.rotation));
                    });
            }
            finally
            {
                UnityEngine.Object.DestroyImmediate(child.gameObject);
                UnityEngine.Object.DestroyImmediate(root.gameObject);
            }
        }

        /// <summary>A four-level chain, root first, each level (localRotation, localScale): the
        /// leaf's lossyScale and rotation (rsf-physics `library::place`).</summary>
        private static void LossyScale(MathInputs g)
        {
            var levels = new Transform[4];
            for (var k = 0; k < levels.Length; k++)
            {
                levels[k] = new GameObject("rsf-math-lossy" + k).transform;
                if (k > 0) levels[k].SetParent(levels[k - 1], false);
            }
            try
            {
                Op("lossy_scale", 400,
                    i =>
                    {
                        var row = new float[0];
                        for (var k = 0; k < levels.Length; k++)
                            row = Cat(row, F(g.Quat(i * 4 + k), Scale(g, i, k)));
                        return row;
                    },
                    a =>
                    {
                        for (var k = 0; k < levels.Length; k++)
                        {
                            levels[k].localRotation = Q(a, k * 7);
                            levels[k].localScale = V(a, k * 7 + 4);
                        }
                        var leaf = levels[levels.Length - 1];
                        return F(leaf.lossyScale, leaf.rotation);
                    });
            }
            finally
            {
                UnityEngine.Object.DestroyImmediate(levels[0].gameObject);
            }
        }

        /// <summary>BallistaGun.MoveMountAnchor's write: a leaf under (root, mid) gets `position = p`;
        /// its stored localPosition, position read back, mid.InverseTransformPoint(p) and
        /// mid.TransformPoint(local) (the sweep origin).</summary>
        private static void SetPosition(MathInputs g)
        {
            var root = new GameObject("rsf-math-setpos-root").transform;
            var mid = new GameObject("rsf-math-setpos-mid").transform;
            var leaf = new GameObject("rsf-math-setpos-leaf").transform;
            mid.SetParent(root, false);
            leaf.SetParent(mid, false);
            try
            {
                Op("set_position", 300,
                    i =>
                    {
                        var at = new Vector3(g.U(-2000, 2000), g.U(-50, 400), g.U(-2000, 2000));
                        var s = i % 3 == 0 ? Scale(g, i, 3) : Vector3.one;
                        return F(g.Quat(i), at, g.Quat(i / 5), new Vector3(g.U(-2, 2), g.U(-2, 2), g.U(-2, 2)), s,
                            at + new Vector3(g.U(-3, 3), g.U(-3, 3), g.U(-3, 3)), new Vector3(g.U(-2, 2), g.U(-2, 2), g.U(-2, 2)));
                    },
                    a =>
                    {
                        root.rotation = Q(a, 0);
                        root.position = V(a, 4);
                        mid.localRotation = Q(a, 7);
                        mid.localPosition = V(a, 11);
                        mid.localScale = V(a, 14);
                        leaf.localPosition = Vector3.zero;
                        var p = V(a, 17);
                        var inverse = mid.InverseTransformPoint(p);
                        var forward = mid.TransformPoint(V(a, 20));
                        leaf.position = p;
                        return F(leaf.localPosition, leaf.position, inverse, forward);
                    });
            }
            finally
            {
                UnityEngine.Object.DestroyImmediate(root.gameObject);
            }
        }

        /// <summary>The managed ops rsf-ai/-nav/-npc call (Mathf, Vector2/3, Plane, Matrix4x4 products,
        /// Rust.Global's Vector3Ex). Appended last so the earlier ops' inputs stay the same.</summary>
        private static void AiOps(MathInputs g)
        {
            Op("v_distance", 400, i => { var v = Pos(g, i); return F(v, i % 2 == 0 ? Pos(g, i / 2) : v + g.Vec(i / 2)); },
                a => F(Vector3.Distance(V(a, 0), V(a, 3))));
            Op("v_move_towards", 400, i => { var v = Pos(g, i); return F(v, v + g.Vec(i / 2) * g.U(0, 3), MaxDelta(g, i / 3)); },
                a => F(Vector3.MoveTowards(V(a, 0), V(a, 3), a[6])));
            Op("f_move_towards", 300, i => F(g.Angle(i) * 0.01f, g.Angle(i / 6) * 0.01f, MaxDelta(g, i / 3)), a => F(Mathf.MoveTowards(a[0], a[1], a[2])));
            Op("smooth_damp", 500,
                i => F(g.Angle(i), g.Angle(i / 6), g.U(-50, 50), i % 9 == 0 ? g.Pow10(-6, -3) : g.U(0.05f, 2), i % 5 == 0 ? float.PositiveInfinity : g.U(0, 40), Dt(g, i / 3)),
                a => { var v = a[2]; var r = Mathf.SmoothDamp(a[0], a[1], ref v, a[3], a[4], a[5]); return F(r, v); });
            Op("round_to_int", 400, i => F(ToInt(g, i)), a => F(Mathf.RoundToInt(a[0])));
            Op("ceil_to_int", 200, i => F(ToInt(g, i)), a => F(Mathf.CeilToInt(a[0])));
            Op("f_cos", 300, i => F(Radians(g, i)), a => F(Mathf.Cos(a[0])));
            Op("f_sin", 300, i => F(Radians(g, i)), a => F(Mathf.Sin(a[0])));
            Op("v2_normalized", 300, i => { var v = g.Vec(i); return F(v.x, v.z); }, a => { var n = new Vector2(a[0], a[1]).normalized; return F(n.x, n.y); });
            Op("normalize_xz", 300, i => F(g.Vec(i)), a => F(V(a, 0).NormalizeXZ()));
            Op("magnitude_xz", 300, i => F(i % 2 == 0 ? g.Vec(i) : Pos(g, i)), a => F(V(a, 0).MagnitudeXZ()));
            Op("plane3", 300, i => { var p = Pos(g, i); return F(p, p + g.Vec(i / 2), p + g.Vec(i / 3)); },
                a => { var p = new Plane(V(a, 0), V(a, 3), V(a, 6)); return F(p.normal, p.distance); });
            Op("v_ops", 300, i => F(g.Vec(i), i % 2 == 0 ? g.Vec(i / 2) : Pos(g, i), g.U(-3, 3)),
                a => { var x = V(a, 0); var y = V(a, 3); var d = a[6]; return F(x + y, x - y, x * d, x / d, x + y * d, (x - y) * d); });
            // NaN in both, a negation (signed zeros), itself, a near neighbour
            Op("v_equals", 200, i =>
                {
                    var v = g.Vec(i);
                    if (i % 4 == 0) v.x = float.NaN;
                    return F(v, i % 4 == 1 ? -v : i % 4 == 3 ? v + g.Dir() * 1e-6f : v);
                },
                a => F(B(V(a, 0).Equals(V(a, 3)))));
            // rows 0..2 of the matrix (each [m_r0, m_r1, m_r2, m_r3]), then the point
            Op("m_mul", 300, i => F(g.Vec(i), g.U(-2000, 2000), g.Vec(i / 2), g.U(-50, 400), g.Vec(i / 3), g.U(-2000, 2000), Pos(g, i / 5)),
                a =>
                {
                    var m = new Matrix4x4();
                    for (var r = 0; r < 3; r++)
                    for (var c = 0; c < 4; c++)
                        m[r, c] = a[r * 4 + c];
                    m[3, 3] = 1f;
                    return F(m.MultiplyPoint3x4(V(a, 12)), m.MultiplyVector(V(a, 12)));
                });
        }

        private static Vector3 Pos(MathInputs g, int i) =>
            i % 3 == 0 ? g.Vec(i) : new Vector3(g.U(-2000, 2000), g.U(-50, 400), g.U(-2000, 2000));

        /// <summary>A step: mostly small, sometimes 0, negative or huge.</summary>
        private static float MaxDelta(MathInputs g, int i) => i % 7 == 0 ? new[] { 0f, -1f, 1e6f, 1e-7f }[g.I(4)] : g.U(0, 2);

        /// <summary>Halves (ties), near-ties, ±2^24 neighbourhood, NaN/∞/out of int range, and plain values.</summary>
        private static float ToInt(MathInputs g, int i)
        {
            switch (i % 5)
            {
                case 0: return g.I(41) - 20 + 0.5f;
                case 1: return (g.I(41) - 20 + 0.5f) + g.Pow10(-7, -5);
                case 2: return new[] { float.NaN, float.PositiveInfinity, float.NegativeInfinity, 3e9f, -3e9f, 2147483520f, -2147483648f, 16777215.5f, -0f, 1e-40f }[g.I(10)];
                case 3: return g.U(-1e6f, 1e6f);
                default: return g.U(-3, 3);
            }
        }

        private static float Radians(MathInputs g, int i) => i % 4 == 0 ? g.Angle(i) * Mathf.Deg2Rad : g.U(-7, 7);

        /// <summary>Unit (most map parts), uniform, or non-uniform with an occasional mirror.</summary>
        private static Vector3 Scale(MathInputs g, int i, int k)
        {
            switch ((i + k) % 4)
            {
                case 0:
                case 1: return Vector3.one;
                case 2: return Vector3.one * g.U(0.5f, 3);
                default: return new Vector3(g.U(0.3f, 3) * (i % 7 == 0 ? -1 : 1), g.U(0.3f, 3), g.U(0.3f, 3));
            }
        }

        /// <summary>The vanilla methods themselves, on inactive gun instances (row input 0 = index into
        /// <see cref="Guns"/>): ClampPitch, ClampYaw and TryGetAppliedAimDir under a root rotation.</summary>
        private static void GunOps(MathInputs g)
        {
            var guns = new BallistaGun[Guns.Length];
            for (var k = 0; k < Guns.Length; k++)
                guns[k] = GameManager.server.CreatePrefab(Guns[k], Vector3.zero, Quaternion.identity, false).GetComponent<BallistaGun>();
            var clampPitch = typeof(BallistaGun).GetMethod("ClampPitch", Any);
            var clampYaw = typeof(BallistaGun).GetMethod("ClampYaw", Any);
            var applied = typeof(BallistaGun).GetMethod("TryGetAppliedAimDir", Any);
            var aimDir = typeof(BallistaGun).GetField("aimDir", Any);
            try
            {
                Op("gun_clamps", guns.Length, i => F(i), a =>
                {
                    var gun = guns[(int)a[0]];
                    return F(gun.pitchClamp.x, gun.pitchClamp.y, gun.yawClamp.x, gun.yawClamp.y);
                });
                Op("clamp_pitch", 300, i => F(i % guns.Length, g.Angle(i / 3)), a => F((float)clampPitch.Invoke(guns[(int)a[0]], new object[] { a[1] })));
                Op("clamp_yaw", 300, i => F(i % guns.Length, g.Angle(i / 3), g.Angle(i / 18)), a => F((float)clampYaw.Invoke(guns[(int)a[0]], new object[] { a[1], a[2] })));
                Op("applied_aim", 450, i => F(i % guns.Length, g.Quat(i / 3), g.Vec(i / 27)), a =>
                {
                    var gun = guns[(int)a[0]];
                    gun.transform.rotation = Q(a, 1);
                    aimDir.SetValue(gun, V(a, 5));
                    var args = new object[] { null };
                    var ok = (bool)applied.Invoke(gun, args);
                    return F(gun.transform.rotation, B(ok), (Quaternion)args[0]);
                });
            }
            finally
            {
                foreach (var gun in guns) UnityEngine.Object.DestroyImmediate(gun.gameObject);
            }
        }

        private static float Dt(MathInputs g, int i) => i % 7 == 0 ? new[] { 0f, 1000f, 0.015f, 1e-6f }[g.I(4)] : g.U(0.005f, 0.05f);

        /// <summary>A vector near <paramref name="v"/> (around SendAimDir's 0.03° threshold), or any.</summary>
        private static Vector3 Near(MathInputs g, int i, Vector3 v) =>
            i % 3 == 2 ? g.Vec(i) : Quaternion.Euler(g.Pow10(-4, 0), g.Pow10(-4, 0), 0) * v * g.U(0.5f, 2);

        private static void Op(string name, int count, Func<int, float[]> make, Func<float[], float[]> eval)
        {
            _sb.Append('"').Append(name).Append("\":[");
            var failed = 0;
            for (var i = 0; i < count; i++)
            {
                var input = make(i);
                float[] row;
                try { row = Cat(input, eval(input)); }
                catch (Exception ex)
                {
                    if (failed++ == 0) Debug.LogWarning($"[rsf-truth] unitymath {name} row {i}: {ex}");
                    continue;
                }
                _sb.Append('[');
                for (var k = 0; k < row.Length; k++)
                {
                    if (k > 0) _sb.Append(',');
                    _sb.Append(BitConverter.SingleToInt32Bits(row[k]).ToString(CultureInfo.InvariantCulture));
                }
                _sb.Append("],");
            }
            if (_sb[_sb.Length - 1] == ',') _sb.Length--;
            _sb.Append("],");
            _rows += count - failed;
        }

        private static float B(bool b) => b ? 1f : 0f;
        private static Vector3 V(float[] a, int at) => new Vector3(a[at], a[at + 1], a[at + 2]);
        private static Quaternion Q(float[] a, int at) => new Quaternion(a[at], a[at + 1], a[at + 2], a[at + 3]);

        private static float[] Cat(float[] a, float[] b)
        {
            var r = new float[a.Length + b.Length];
            a.CopyTo(r, 0);
            b.CopyTo(r, a.Length);
            return r;
        }

        /// <summary>Flattens floats, Vector3s and Quaternions (x, y, z, w) into one row.</summary>
        private static float[] F(params object[] parts)
        {
            var n = 0;
            foreach (var p in parts) n += p is Vector3 ? 3 : p is Quaternion ? 4 : 1;
            var r = new float[n];
            var k = 0;
            foreach (var p in parts)
                switch (p)
                {
                    case Vector3 v: r[k++] = v.x; r[k++] = v.y; r[k++] = v.z; break;
                    case Quaternion q: r[k++] = q.x; r[k++] = q.y; r[k++] = q.z; r[k++] = q.w; break;
                    case int i: r[k++] = i; break;
                    default: r[k++] = (float)p; break;
                }
            return r;
        }
    }
}
