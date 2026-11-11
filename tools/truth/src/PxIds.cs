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
    /// back-pointer to its core. See research/physx-stage11.md.
    /// </summary>
    internal static class PxIds
    {
        private static readonly long[] O = Layout();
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

        internal static long P(long addr) => Read(addr, 8, out var v) ? v : 0;
        internal static long U(long addr) => Read(addr, 4, out var v) ? v : -1;

        /// The RigidSim of actor `a` (PxRigidDynamic* or PxRigidStatic*), 0 if the walk fails.
        private static long SimOf(long a, bool stat)
        {
            var core = a + O[stat ? 1 : 0];
            var sim = P(core + O[2]);
            return sim != 0 && P(sim + O[5]) == core ? sim : 0;
        }

        private static long Native(UnityEngine.Object o) => o == null ? 0 : ((IntPtr)CachedPtr.GetValue(o)).ToInt64();

        /// Scans the native object for a pointer to an actor (or to a shape whose actor) passes SimOf.
        /// A Rigidbody's hit must also hold its worldCenterOfMass: a scan past the object's end
        /// lands in a neighbouring Rigidbody and would cache that slot (research/physx-stage14.md).
        private static long Find(UnityEngine.Object o, string kind)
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
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)U(addr + 4 * i)).ToString("x8"));
        }

        private static void Core(StringBuilder sb, string tag, int i, Rigidbody rb)
        {
            sb.Append("core ").Append(tag).Append(' ').Append(i);
            // A merged DroppedItem is retired to the entity pool: its stale sim still reads.
            var ent = rb.GetComponentInParent<BaseEntity>();
            var sim = !rb.gameObject.activeInHierarchy || (ent != null && ent.IsDestroyed) ? 0 : Find(rb, "rb");
            if (sim == 0) { sb.Append(" ?\n"); return; }
            var core = P(sim + O[5]) + O[21];
            sb.Append(" b2w"); Floats(sb, core, 7);
            sb.Append(" b2a"); Floats(sb, core + O[22], 7);
            if (O.Length > 27)
            {
                sb.Append(" wc"); Floats(sb, core + O[27], 2);
                sb.Append(" ni ").Append(U(core + O[27] + 8)).Append(' ').Append(U(core + O[27] + 12));
            }
            sb.Append(" tf"); DropOracle.Q(sb, rb.transform.rotation); DropOracle.V(sb, rb.transform.position);
            var e = P(sim + O[6]);
            var el0 = e == 0 ? -1 : U(e + O[8]) & 0x7fffffff;
            var data = e == 0 ? 0 : CacheData(sb, P(sim + O[4]), core, el0);
            for (int n = 0; data != 0 && e != 0 && n < 8; n++, e = P(e + O[7]))
            {
                sb.Append(" tc");
                Floats(sb, data + (U(e + O[8]) & 0x7fffffff) * O[26], 7);
            }
            var head = new StringBuilder();
            PxBounds.Append(sb, head, P(sim + O[4]), core, el0);
            sb.Append('\n').Append(head);
        }

        private static Dictionary<long, string> names;

        /// `act <tag> <n> <rid>:<owner>[:kin]@x,y,z …`: Scene::mActiveBodies (kinematics first), each
        /// body's RigidSim ID, owner and body2World position, owners from every Rigidbody once.
        internal static void Active(StringBuilder sb, string tag)
        {
            if (!CoreOn || scene == 0 || O.Length < 27) return;
            if (names == null)
            {
                names = new Dictionary<long, string>();
                foreach (var rb in UnityEngine.Object.FindObjectsByType<Rigidbody>(FindObjectsSortMode.None))
                {
                    var ent = rb.GetComponentInParent<BaseEntity>();
                    names[Rid(rb)] = (ent != null ? ent.GetType().Name : rb.gameObject.name.Replace(' ', '_')) + (rb.isKinematic ? ":kin" : "");
                }
            }
            long n = U(scene + O[15] + O[18]), data = P(scene + O[15] + O[17]);
            sb.Append("act ").Append(tag).Append(' ').Append(n);
            for (long i = 0; i < n && i < 256; i++)
            {
                var core = P(data + 8 * i);
                var rid = U(P(core + O[2]) + O[3]);
                sb.Append(' ').Append(rid).Append(':').Append(names.TryGetValue(rid, out var nm) ? nm : "?");
                for (int c = 0; c < 3; c++)
                {
                    Read(core + O[21] + 16 + 4 * c, 4, out var v);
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
            long Data(long d) => P(P(P(sc + O[23] + d) + O[24]) + O[25]);
            if (cacheShift != long.MinValue) return Data(cacheShift);
            Read(core + 16, 4, out var bx);
            var x = BitConverter.Int32BitsToSingle((int)bx);
            for (long d = -64; d <= 64; d += 8)
            {
                var data = Data(d);
                if (data == 0 || !Read(data + el * O[26] + 16, 4, out var cx)) continue;
                if (!(Math.Abs(BitConverter.Int32BitsToSingle((int)cx) - x) <= 50f)) continue;
                cacheShift = d;
                sb.Append(" fix ").Append(d);
                return data;
            }
            return 0;
        }

        /// Every enabled collider and Rigidbody of the world, counted per owner kind, with the ID range.
        internal static void Census(StringBuilder sb)
        {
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
                Add("rb " + (rb.isKinematic ? "kin " : "dyn ") + (ent != null ? ent.GetType().Name : "-"), Rid(rb));
                if (scene == 0) Body(new StringBuilder(), rb);
            }
            foreach (var c in UnityEngine.Object.FindObjectsByType<Collider>(FindObjectsSortMode.None))
            {
                if (!c.enabled || c.attachedRigidbody != null) continue;
                var ent = c.GetComponentInParent<BaseEntity>();
                Add("static " + (c.isTrigger ? "trigger " : "") + (ent != null ? ent.GetType().Name : "map"), Rid(c));
                if (scene == 0) Body(new StringBuilder(), c);
            }
            foreach (var g in groups)
                sb.Append("census ").Append(g.Key.Replace(' ', '/')).Append(' ').Append(g.Value[0]).Append(' ')
                  .Append(g.Value[2] < 0 ? "-" : g.Value[1] + ".." + g.Value[2]).Append(" unread ").Append(g.Value[3]).Append('\n');
        }
    }
}
