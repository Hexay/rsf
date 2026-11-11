using System;
using System.Collections.Generic;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// DropOracle's native body readouts (`RSF_DROP_CORE=1`), over PxIds' walks. Kept out of
    /// PxIds.cs, which tools/tap links on its own.
    /// </summary>
    internal static class PxCores
    {
        private static long[] O => PxIds.O;

        internal static bool CoreOn => Environment.GetEnvironmentVariable("RSF_DROP_CORE") == "1";

        /// `core <tag> <i> b2w … b2a … tf … tc …` for the case's body (i 0) and each spawned extra:
        /// PxsBodyCore body2World and body2Actor, the Transform, each shape's transform-cache entry
        /// (q then p, f32 bits in hex). Offsets 21–27 = crates/rsf-physx/cpp/core_probe.cpp,
        /// plus wakeCounter/solverWakeCounter (` wc`) and numCounted/numBodyInteractions (` ni`).
        internal static void Cores(StringBuilder sb, string tag, Rigidbody rb, List<DropPile.Extra> extras)
        {
            if (!CoreOn || O.Length < 27) return;
            Core(sb, tag, 0, rb);
            for (int i = 0; i < extras.Count; i++)
                if (extras[i].Rb != null) Core(sb, tag, i + 1, extras[i].Rb);
        }

        private static void Floats(StringBuilder sb, long addr, int n)
        {
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)PxIds.U(addr + 4 * i)).ToString("x8"));
        }

        private static void Core(StringBuilder sb, string tag, int i, Rigidbody rb)
        {
            sb.Append("core ").Append(tag).Append(' ').Append(i);
            // A merged DroppedItem is retired to the entity pool: its stale sim still reads.
            var ent = rb.GetComponentInParent<BaseEntity>();
            var sim = !rb.gameObject.activeInHierarchy || (ent != null && ent.IsDestroyed) ? 0 : PxIds.Find(rb, "rb");
            if (sim == 0) { sb.Append(" ?\n"); return; }
            var core = PxIds.P(sim + O[5]) + O[21];
            sb.Append(" b2w"); Floats(sb, core, 7);
            sb.Append(" b2a"); Floats(sb, core + O[22], 7);
            if (O.Length > 27)
            {
                sb.Append(" wc"); Floats(sb, core + O[27], 2);
                sb.Append(" ni ").Append(PxIds.U(core + O[27] + 8)).Append(' ').Append(PxIds.U(core + O[27] + 12));
            }
            sb.Append(" tf"); DropOracle.Q(sb, rb.transform.rotation); DropOracle.V(sb, rb.transform.position);
            var e = PxIds.P(sim + O[6]);
            var el0 = e == 0 ? -1 : PxIds.U(e + O[8]) & 0x7fffffff;
            var data = e == 0 ? 0 : CacheData(sb, PxIds.P(sim + O[4]), core, el0);
            for (int n = 0; data != 0 && e != 0 && n < 8; n++, e = PxIds.P(e + O[7]))
            {
                sb.Append(" tc");
                Floats(sb, data + (PxIds.U(e + O[8]) & 0x7fffffff) * O[26], 7);
            }
            var head = new StringBuilder();
            PxBounds.Append(sb, head, PxIds.P(sim + O[4]), core, el0);
            sb.Append('\n').Append(head);
        }

        private static Dictionary<long, string> names;

        /// `act <tag> <n> <rid>:<owner>[:kin]@x,y,z …`: Scene::mActiveBodies (kinematics first), each
        /// body's RigidSim ID, owner and body2World position, owners from every Rigidbody once.
        internal static void Active(StringBuilder sb, string tag)
        {
            var scene = PxIds.Scene;
            if (!CoreOn || scene == 0 || O.Length < 27) return;
            if (names == null)
            {
                names = new Dictionary<long, string>();
                foreach (var rb in UnityEngine.Object.FindObjectsByType<Rigidbody>(FindObjectsSortMode.None))
                {
                    var ent = rb.GetComponentInParent<BaseEntity>();
                    names[PxIds.Rid(rb)] = (ent != null ? ent.GetType().Name : rb.gameObject.name.Replace(' ', '_')) + (rb.isKinematic ? ":kin" : "");
                }
            }
            long n = PxIds.U(scene + O[15] + O[18]), data = PxIds.P(scene + O[15] + O[17]);
            sb.Append("act ").Append(tag).Append(' ').Append(n);
            for (long i = 0; i < n && i < 256; i++)
            {
                var core = PxIds.P(data + 8 * i);
                var rid = PxIds.U(PxIds.P(core + O[2]) + O[3]);
                sb.Append(' ').Append(rid).Append(':').Append(names.TryGetValue(rid, out var nm) ? nm : "?");
                for (int c = 0; c < 3; c++)
                {
                    PxIds.Read(core + O[21] + 16 + 4 * c, 4, out var v);
                    sb.Append(c == 0 ? '@' : ',').Append(BitConverter.Int32BitsToSingle((int)v).ToString("F2"));
                }
            }
            sb.Append('\n');
        }

        private static long cacheShift = long.MinValue;

        /// The transform cache's array: Scene::mLLContext may sit off ours in Unity's build, so the
        /// shift is found once (` fix <d>` in that line) as the one whose entry lies within 50 m of the body.
        private static long CacheData(StringBuilder sb, long sc, long core, long el)
        {
            long Data(long d) => PxIds.P(PxIds.P(PxIds.P(sc + O[23] + d) + O[24]) + O[25]);
            if (cacheShift != long.MinValue) return Data(cacheShift);
            PxIds.Read(core + 16, 4, out var bx);
            var x = BitConverter.Int32BitsToSingle((int)bx);
            for (long d = -64; d <= 64; d += 8)
            {
                var data = Data(d);
                if (data == 0 || !PxIds.Read(data + el * O[26] + 16, 4, out var cx)) continue;
                if (!(Math.Abs(BitConverter.Int32BitsToSingle((int)cx) - x) <= 50f)) continue;
                cacheShift = d;
                sb.Append(" fix ").Append(d);
                return data;
            }
            return 0;
        }
    }
}
