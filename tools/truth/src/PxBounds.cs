using System;
using System.Text;

namespace Rsf.Truth
{
    /// <summary>
    /// ` bp cd <f32> b <min max>` on a `core` line: the shape's broadphase contact distance and bounds
    /// (Sc::Scene::mContactDistance / mBoundsArray[element]). Unity's Scene is laid out off ours, so
    /// both are found once by content (` bpscan` line): a pointer in the Scene whose array holds
    /// bounds around the body's position, and one whose array holds 0.01 (the default contact
    /// offset) for most elements. See docs/archive/physx/physx-stage13.md.
    /// </summary>
    internal static class PxBounds
    {
        private const long SceneSpan = 0x4000;
        private const uint DefaultOffsetBits = 0x3c23d70a;
        private static long[] bounds = { -1, 0 }, cd = { -1, 0 };
        private static bool scanned;

        private static float F(long addr) => PxIds.Read(addr, 4, out var v) ? BitConverter.Int32BitsToSingle((int)v) : float.NaN;

        private static bool HoldsBounds(long data, long el, float x, float y, float z)
        {
            var b = data + 24 * el;
            float[] p = { x, y, z };
            for (int c = 0; c < 3; c++)
            {
                float lo = F(b + 4 * c), hi = F(b + 12 + 4 * c);
                if (!(lo <= p[c] && p[c] <= hi && hi - lo < 10f)) return false;
            }
            return true;
        }

        private static bool HoldsContactDistances(long data, long el)
        {
            var own = F(data + 4 * el);
            if (!(own >= 0.0099f && own < 5f)) return false;
            int hits = 0;
            for (int i = 0; i < 32; i++)
                if (PxIds.Read(data + 4 * i, 4, out var v) && (uint)v == DefaultOffsetBits) hits++;
            return hits >= 8;
        }

        private static void Scan(StringBuilder sb, long scene, long el, float x, float y, float z)
        {
            scanned = true;
            sb.Append("bpscan");
            for (long off = 0; off < SceneSpan; off += 8)
            {
                var p = PxIds.P(scene + off);
                if (p == 0) continue;
                // inner -8: the array lies inside the Scene, p is its data.
                for (long inner = -8; inner <= 24; inner += 8)
                {
                    var d = inner < 0 ? p : PxIds.P(p + inner);
                    if (d == 0) continue;
                    if (HoldsBounds(d, el, x, y, z)) { sb.Append(" b:").Append(off).Append('+').Append(inner); if (bounds[0] < 0) bounds = new[] { off, inner }; }
                    if (HoldsContactDistances(d, el)) { sb.Append(" cd:").Append(off).Append('+').Append(inner); if (cd[0] < 0) cd = new[] { off, inner }; }
                }
            }
            sb.Append('\n');
            if (bounds[0] >= 0) BroadPhase(sb, scene);
        }

        /// `bpmgr`/`bpobj` lines: the AABBManager is a Scene pointer whose object holds both array
        /// pointers; each polymorphic object it points to (one is the BroadPhase) is printed with
        /// its first 512 bytes and its first 24 vtable slots, relative to UnityPlayer.so.
        private static void BroadPhase(StringBuilder sb, long scene)
        {
            long bArr = PxIds.P(scene + bounds[0]), cArr = PxIds.P(scene + cd[0]);
            for (long off = 0; off < SceneSpan; off += 8)
            {
                var m = PxIds.P(scene + off);
                if (m == 0 || m == bArr || m == cArr) continue;
                bool hasB = false, hasC = false;
                for (long i = 0; i < 1024; i += 8) { var v = PxIds.P(m + i); hasB |= v == bArr; hasC |= v == cArr; }
                if (!hasB || !hasC) continue;
                sb.Append("bpmgr ").Append(off).Append(" vtables");
                for (long i = 0; i < 1024; i += 8)
                {
                    var q = PxIds.P(m + i);
                    var vt = q == 0 ? 0 : PxIds.P(q);
                    if (vt > Base && vt < Base + 0x4000000) sb.Append(' ').Append(i).Append(':').Append((vt - Base).ToString("x"));
                }
                sb.Append('\n');
                for (long i = 0; i < 1024; i += 8)
                {
                    var q = PxIds.P(m + i);
                    var vt = q == 0 ? 0 : PxIds.P(q);
                    if (!(vt > Base && vt < Base + 0x4000000)) continue;
                    sb.Append("bpobj ").Append(off).Append(' ').Append(i).Append(" obj");
                    Hex(sb, q, 128);
                    sb.Append(" vt");
                    for (int s = 0; s < 24; s++) sb.Append(' ').Append((PxIds.P(vt + 8 * s) - Base).ToString("x"));
                    sb.Append('\n');
                }
            }
        }

        private static long baseAddr = -1;

        /// UnityPlayer.so's load address (vtables print relative to it, as objdump's VAs).
        private static long Base
        {
            get
            {
                if (baseAddr >= 0) return baseAddr;
                baseAddr = 0;
                foreach (var l in System.IO.File.ReadLines("/proc/self/maps"))
                    if (l.EndsWith("UnityPlayer.so")) { baseAddr = Convert.ToInt64(l.Substring(0, l.IndexOf('-')), 16); break; }
                return baseAddr;
            }
        }

        // Re-read through the Scene each line: the arrays reallocate as they grow.
        private static long Data(long scene, long[] at)
        {
            if (at[0] < 0) return 0;
            var p = PxIds.P(scene + at[0]);
            return at[1] < 0 ? p : PxIds.P(p + at[1]);
        }

        internal static void Append(StringBuilder sb, StringBuilder head, long scene, long core, long el)
        {
            if (scene == 0 || el < 0) return;
            if (!scanned) Scan(head, scene, el, F(core + 16), F(core + 20), F(core + 24));
            long c = Data(scene, cd), b = Data(scene, bounds);
            sb.Append(" bp cd");
            if (c != 0) Hex(sb, c + 4 * el, 1); else sb.Append(" ?");
            sb.Append(" b");
            if (b != 0) Hex(sb, b + 24 * el, 6); else sb.Append(" ?");
            // PxsRigidCore mFlags + solver iteration counts; PxsBodyCore linearVelocity, maxPenBias, angularVelocity.
            sb.Append(" fl"); Hex(sb, core + 28, 1);
            sb.Append(" v"); Hex(sb, core + 64, 7);
        }

        private static void Hex(StringBuilder sb, long addr, int n)
        {
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)PxIds.U(addr + 4 * i)).ToString("x8"));
        }
    }
}
