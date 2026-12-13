using System;
using System.Collections.Generic;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// PhysX's RigidSim IDs and ID pool, read from vanilla's native objects through /proc/self/mem
    /// (a bad address fails the read instead of crashing). Offsets = ours (`drop-spike --layout`,
    /// crates/rsf-physx/cpp/ids.cpp; env RSF_PX_LAYOUT overrides), except Sc::Scene's ID trackers,
    /// 16 bytes later in Unity's build (the `trackers` line), each walk checked by the RigidSim's
    /// back-pointer to its core. See docs/archive/physx/physx-stage11.md. tools/tap links this file alone.
    /// </summary>
    internal static class PxIds
    {
        internal static readonly long[] O = Layout();
        private static int fd = -1;
        private static readonly byte[] Buf = new byte[8];
        private static readonly FieldInfo CachedPtr = typeof(UnityEngine.Object).GetField("m_CachedPtr", BindingFlags.NonPublic | BindingFlags.Instance);
        /// Byte offset in a native Rigidbody/Collider where its actor (or shape) pointer was found last.
        private static readonly Dictionary<string, int> Slot = new Dictionary<string, int>();

        [DllImport("libc.so.6", SetLastError = true)] private static extern int open(string path, int flags);
        [DllImport("libc.so.6", SetLastError = true)] private static extern long pread(int fd, byte[] buf, long count, long offset);

        private static long[] Layout()
        {
            var env = Environment.GetEnvironmentVariable("RSF_PX_LAYOUT");
            var s = string.IsNullOrEmpty(env) ? "128,128,0,88,72,80,56,0,16,4304,4312,8,0,8,48,32,48,0,8,16,40,16,32,1840,2584,8,32,140" : env;
            return Array.ConvertAll(s.Split(','), long.Parse);
        }

        internal static bool Read(long addr, int n, out long v)
        {
            v = 0;
            if (addr <= 0x10000 || addr >= 0x7fffffffffff) return false;
            if (fd < 0) fd = open("/proc/self/mem", 0);
            if (fd < 0 || pread(fd, Buf, n, addr) != n) return false;
            v = n == 8 ? BitConverter.ToInt64(Buf, 0) : BitConverter.ToUInt32(Buf, 0);
            return true;
        }

        /// `n` bytes at `addr`, null if the read fails.
        internal static byte[] Bytes(long addr, int n)
        {
            if (addr <= 0x10000 || addr >= 0x7fffffffffff) return null;
            if (fd < 0) fd = open("/proc/self/mem", 0);
            var buf = new byte[n];
            return fd >= 0 && pread(fd, buf, n, addr) == n ? buf : null;
        }

        internal static long P(long addr) =>Read(addr, 8, out var v) ? v : 0;
        internal static long U(long addr) => Read(addr, 4, out var v) ? v : -1;

        /// The RigidSim of actor `a` (PxRigidDynamic* or PxRigidStatic*), 0 if the walk fails.
        internal static long SimOf(long a, bool stat)
        {
            var core = a + O[stat ? 1 : 0];
            var sim = P(core + O[2]);
            return sim != 0 && P(sim + O[5]) == core ? sim : 0;
        }

        internal static long Native(UnityEngine.Object o) => o == null ? 0 : ((IntPtr)CachedPtr.GetValue(o)).ToInt64();

        /// Scans the native object for a pointer to an actor (or to a shape whose actor) passes SimOf.
        /// A Rigidbody's hit must also hold its worldCenterOfMass: a scan past the object's end
        /// lands in a neighbouring Rigidbody and would cache that slot (docs/archive/physx/physx-stage14.md).
        internal static long Find(UnityEngine.Object o, string kind)
        {
            var n = Native(o);
            if (n == 0) return 0;
            var rb = o as Rigidbody;
            long Try(int off)
            {
                var p = P(n + off);
                if (p == 0) return 0;
                var s = SimOf(p, false);
                if (s == 0) s = SimOf(p, true);
                if (s == 0 && O[20] >= 0) { var a = P(p + O[20]); if (a != 0) { s = SimOf(a, false); if (s == 0) s = SimOf(a, true); } }
                return s != 0 && (rb == null || Holds(s, rb.worldCenterOfMass)) ? s : 0;
            }
            if (Slot.TryGetValue(kind, out var known)) { var s = Try(known); if (s != 0) return s; }
            for (int off = 8; off < 0x400; off += 8)
            {
                var s = Try(off);
                if (s != 0) { Slot[kind] = off; return s; }
            }
            return 0;
        }

        /// A Rigidbody's PxRigidDynamic*, 0 if unread (Find's slot must hold the actor itself, not a shape).
        internal static long Actor(Rigidbody rb)
        {
            if (O == null || CachedPtr == null || Find(rb, "rb") == 0) return 0;
            var a = P(Native(rb) + Slot["rb"]);
            return SimOf(a, false) != 0 ? a : 0;
        }

        /// Whether RigidSim `sim`'s body2World position is `p` (to 1 mm).
        private static bool Holds(long sim, Vector3 p)
        {
            var at = P(sim + O[5]) + O[21] + 16;
            for (int i = 0; i < 3; i++)
            {
                if (!Read(at + 4 * i, 4, out var bits)) return false;
                if (Math.Abs(BitConverter.Int32BitsToSingle((int)bits) - p[i]) > 1e-3f) return false;
            }
            return true;
        }

        /// RigidSim ID of a Rigidbody's actor or a Collider's actor (static or its body's); -1 unknown.
        internal static long Rid(UnityEngine.Object o)
        {
            if (O == null || CachedPtr == null) return -1;
            var sim = Find(o, o is Rigidbody ? "rb" : "col");
            return sim == 0 ? -1 : U(sim + O[3]);
        }

        private static long scene;

        /// The Sc::Scene of the last body read by Body (0 before).
        internal static long Scene => scene;

        internal static bool On => Environment.GetEnvironmentVariable("RSF_DROP_IDS") == "1";

        /// `<tag>[ rid … el …] pool …` (newline included); `o` null: the pool alone.
        internal static void Line(StringBuilder sb, string tag, UnityEngine.Object o = null)
        {
            if (!On) return;
            sb.Append(tag);
            if (o != null) Body(sb, o);
            Pool(sb);
            sb.Append('\n');
        }

        /// ` rid <id> el <element ids>` of `o`, remembering its scene for Pool.
        internal static void Body(StringBuilder sb, UnityEngine.Object o)
        {
            var sim = O == null || CachedPtr == null ? 0 : Find(o, o is Rigidbody ? "rb" : "col");
            if (sim == 0) { sb.Append(" rid -1"); return; }
            scene = P(sim + O[4]);
            sb.Append(" rid ").Append(U(sim + O[3])).Append(" el");
            var e = P(sim + O[6]);
            for (int i = 0; e != 0 && i < 64; i++, e = P(e + O[7])) sb.Append(' ').Append(U(e + O[8]) & 0x7fffffff);
        }

        /// ` pool <current> <free> <pending> top <up to 8 free IDs, next reused first> active <n> <kinematic>`.
        internal static void Pool(StringBuilder sb)
        {
            if (scene == 0) { sb.Append(" pool ?"); return; }
            var t = P(scene + O[9]);
            var pool = t + O[11];
            var free = pool + O[13];
            long data = P(free + O[17]), n = U(free + O[18]);
            sb.Append(" pool ").Append(U(pool + O[12])).Append(' ').Append(n).Append(' ').Append(U(t + O[14] + O[18])).Append(" top");
            for (long i = n - 1; i >= 0 && i >= n - 8; i--) sb.Append(' ').Append(U(data + 4 * i));
            sb.Append(" active ").Append(U(scene + O[15] + O[18])).Append(' ').Append(U(scene + O[16]));
        }

        /// Constraint offsets, ours (`drop-spike --constraint-layout`, cpp/constraint_ids.cpp order; env RSF_PX_CLAYOUT):
        /// Scene::mConstraints, its entries, its count, ConstraintCore::mSim, the Dy::Constraint index,
        /// ConstraintSim::mBodies, ConstraintSim::mCore, Scene::mConstraintIDTracker.
        internal static readonly long[] C = Array.ConvertAll((Environment.GetEnvironmentVariable("RSF_PX_CLAYOUT") is string c && c != "" ? c : "2000,8,52,80,72,104,88,4272").Split(','), long.Parse);

        /// `pool <current> <free> <pending> free <ids, next reused first> cons <id>:<rid0>:<rid1>:<actor0>:<actor1> …`
        /// for Sc::Scene `sc` (rid −1, actor 0: static or world), or "" when the walk fails. Unity's trackers sit 16
        /// bytes after ours (Trackers); mConstraints is tried at both, each entry checked by its sim's mCore.
        internal static string Constraints(long sc)
        {
            if (sc == 0) return "";
            foreach (var shift in new long[] { 16, 0 })
            {
                long set = sc + C[0] + shift, entries = P(set + C[1]), n = U(set + C[2]);
                if (entries == 0 || n <= 0 || n > 100000) continue;
                var cons = new StringBuilder();
                bool ok = true;
                for (long i = 0; i < n && ok; i++)
                {
                    var core = P(entries + 8 * i);
                    var sim = P(core + C[3]);
                    if (sim == 0 || P(sim + C[6]) != core) { ok = false; break; }
                    cons.Append(' ').Append(U(sim + C[4]));
                    for (int b = 0; b < 2; b++)
                    {
                        var body = P(sim + C[5] + 8 * b);
                        cons.Append(':').Append(body == 0 ? -1 : U(body + O[3]));
                    }
                    for (int b = 0; b < 2; b++)
                    {
                        var body = P(sim + C[5] + 8 * b);
                        cons.Append(':').Append(body == 0 ? "0" : (P(body + O[5]) - O[0]).ToString("x"));
                    }
                }
                if (!ok) continue;
                var t = P(sc + C[7] + shift);
                var pool = t + O[11];
                var free = pool + O[13];
                long data = P(free + O[17]), nf = U(free + O[18]);
                var sb = new StringBuilder("pool ").Append(U(pool + O[12])).Append(' ').Append(nf).Append(' ').Append(U(t + O[14] + O[18])).Append(" free");
                for (long i = nf - 1; i >= 0; i--) sb.Append(' ').Append(U(data + 4 * i));
                return sb.Append(" cons").Append(cons).ToString();
            }
            return "";
        }

        /// The Sc::Scene of a Rigidbody's actor, 0 if unread.
        internal static long SceneOf(Rigidbody rb)
        {
            var sim = O == null || CachedPtr == null || rb == null ? 0 : Find(rb, "rb");
            return sim == 0 ? 0 : P(sim + O[4]);
        }

        /// ` trackers` + per Sc::Scene slot near mRigidIDTracker (offset, current, free count): Unity's
        /// Scene may be laid out off ours; the order is constraint, shape, rigid, element.
        internal static void Trackers(StringBuilder sb)
        {
            if (scene == 0) return;
            sb.Append("trackers");
            for (long d = -32; d <= 32; d += 8)
            {
                var t = P(scene + O[9] + d);
                var pool = t + O[11];
                sb.Append(' ').Append(O[9] + d).Append(':').Append(t == 0 ? -1 : U(pool + O[12])).Append('/').Append(t == 0 ? -1 : U(pool + O[13] + O[18]));
            }
            sb.Append('\n');
        }

        /// Every enabled collider and Rigidbody of the world, counted per owner kind, with the ID range.
        internal static void Census(StringBuilder sb, bool layers = false)
        {
            string L(Component c) => layers ? " L" + c.gameObject.layer : "";
            var groups = new SortedDictionary<string, long[]>(StringComparer.Ordinal);
            void Add(string key, long rid)
            {
                if (!groups.TryGetValue(key, out var g)) groups[key] = g = new long[] { 0, long.MaxValue, -1, 0 };
                g[0]++;
                if (rid < 0) { g[3]++; return; }
                g[1] = Math.Min(g[1], rid); g[2] = Math.Max(g[2], rid);
            }
            foreach (var rb in UnityEngine.Object.FindObjectsByType<Rigidbody>(FindObjectsSortMode.None))
            {
                var ent = rb.GetComponentInParent<BaseEntity>();
                Add("rb " + (rb.isKinematic ? "kin " : "dyn ") + (ent != null ? ent.GetType().Name : "-") + L(rb), Rid(rb));
                if (scene == 0) Body(new StringBuilder(), rb);
            }
            foreach (var c in UnityEngine.Object.FindObjectsByType<Collider>(FindObjectsSortMode.None))
            {
                if (!c.enabled || c.attachedRigidbody != null) continue;
                var ent = c.GetComponentInParent<BaseEntity>();
                Add("static " + (c.isTrigger ? "trigger " : "") + (ent != null ? ent.GetType().Name : "map") + L(c), Rid(c));
                if (scene == 0) Body(new StringBuilder(), c);
            }
            foreach (var g in groups)
                sb.Append("census ").Append(g.Key.Replace(' ', '/')).Append(' ').Append(g.Value[0]).Append(' ')
                  .Append(g.Value[2] < 0 ? "-" : g.Value[1] + ".." + g.Value[2]).Append(" unread ").Append(g.Value[3]).Append('\n');
        }
    }
}
