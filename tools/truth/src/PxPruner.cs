using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// RSF_PRUNER_OUT: the scene's live static BVHPruner (Unity's PhysX-Custom b2 tree,
    /// research/physx-pruner.md) as text: a `pruner` header, one `n` line per reachable node
    /// (index, child1/handle, child2, parent, height, flags, box min/max as f32 hex) and one `leaf`
    /// line per leaf with its payload's Collider (kind, layer, trigger, owner, path; `?` unmatched).
    /// UnityPlayer.so 26139947 offsets: vtable GOT 0x222e270; pruner +0x18 payloads, +0x20
    /// handle→index, +0x38 nodes, +0x40 root, +0x44 count, +0xe8 built.
    /// </summary>
    internal static class PxPruner
    {
        private const long VtableGot = 0x222e270;

        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_PRUNER_OUT"));

        public static void Run()
        {
            var output = Environment.GetEnvironmentVariable("RSF_PRUNER_OUT");
            var sb = new StringBuilder();
            Dump(sb);
            File.WriteAllText(output, sb.ToString());
            File.WriteAllText(output + ".done", "1");
            Debug.Log("[rsf-truth] pruner dump written");
        }

        private static long PlayerBase()
        {
            foreach (var line in File.ReadAllLines("/proc/self/maps"))
            {
                var f = line.Split((char[])null, StringSplitOptions.RemoveEmptyEntries);
                if (f.Length >= 6 && f[5].EndsWith("/UnityPlayer.so") && f[2] == "00000000")
                    return Convert.ToInt64(f[0].Split('-')[0], 16);
            }
            return 0;
        }

        private static long FindPruner(long scene, long vt, StringBuilder sb)
        {
            for (long page = (scene & ~0xfffL) - 0x10000; page < scene + 0x10000; page += 0x1000)
            {
                var b = PxIds.Bytes(page, 0x1000);
                if (b == null) continue;
                for (int i = 0; i < 0x1000; i += 8)
                {
                    var p = BitConverter.ToInt64(b, i);
                    if (p <= 0x10000 || PxIds.P(p) != vt) continue;
                    sb.Append("found ").Append((page + i - scene).ToString("x")).Append(" type ").Append(PxIds.U(page + i + 0x28)).Append('\n');
                    return p;
                }
            }
            return 0;
        }

        /// One reachable tree node: index, child1/handle, child2, parent, flags, box words.
        internal struct Node
        {
            public int I, C1, C2, Parent, Flags;
            public uint[] Box;
        }

        /// The live tree's nodes by index and each leaf's Collider (`null` unmatched), without syncing.
        internal static bool Snapshot(StringBuilder sb, out Dictionary<int, Node> nodes, out Dictionary<int, Collider> leafColliders)
        {
            nodes = new Dictionary<int, Node>();
            leafColliders = new Dictionary<int, Collider>();
            var player = PlayerBase();
            var vt = player == 0 ? 0 : PxIds.P(player + VtableGot) + 0x10;
            var colliders = UnityEngine.Object.FindObjectsByType<Collider>(FindObjectsSortMode.None);
            var shapes = new Dictionary<long, Collider>();
            foreach (var c in colliders)
            {
                if (c.attachedRigidbody != null) continue;
                var s = PxShapes.Shape(c);
                if (s != 0) shapes[s] = c;
                if (PxIds.Scene == 0 && s != 0) PxIds.Body(new StringBuilder(), c);
            }
            var pr = vt == 0 || PxIds.Scene == 0 ? 0 : FindPruner(PxIds.Scene, vt, sb);
            if (pr == 0) return false;
            long nodeBase = PxIds.P(pr + 0x38), payloads = PxIds.P(pr + 0x18), toIndex = PxIds.P(pr + 0x20);
            var leaves = new List<(int, long, long)>();
            var stack = new Stack<int>();
            var root = (int)PxIds.U(pr + 0x40);
            if (root >= 0) stack.Push(root);
            while (stack.Count > 0)
            {
                var i = stack.Pop();
                var w = PxIds.Bytes(nodeBase + 40L * i, 40);
                if (w == null) continue;
                var n = new Node { I = i, C1 = BitConverter.ToInt32(w, 0x18), C2 = BitConverter.ToInt32(w, 0x1c), Parent = BitConverter.ToInt32(w, 0x20), Flags = BitConverter.ToUInt16(w, 0x26), Box = new uint[6] };
                for (int k = 0; k < 6; k++) n.Box[k] = BitConverter.ToUInt32(w, 4 * k);
                nodes[i] = n;
                if ((n.Flags & 4) != 0)
                {
                    var p = payloads + 16L * PxIds.U(toIndex + 4L * n.C1);
                    leaves.Add((i, PxIds.P(p), PxIds.P(p + 8)));
                }
                else
                {
                    stack.Push(n.C2);
                    stack.Push(n.C1);
                }
            }
            long delta = BestDelta(leaves, shapes);
            foreach (var (i, d0, _) in leaves) leafColliders[i] = shapes.TryGetValue(d0 - delta, out var c) ? c : null;
            return true;
        }

        private static void Dump(StringBuilder sb)
        {
            Physics.SyncTransforms();
            var player = PlayerBase();
            var vt = player == 0 ? 0 : PxIds.P(player + VtableGot) + 0x10;
            var colliders = UnityEngine.Object.FindObjectsByType<Collider>(FindObjectsSortMode.None);
            var shapes = new Dictionary<long, Collider>();
            foreach (var c in colliders)
            {
                if (c.attachedRigidbody != null) continue;
                var s = PxShapes.Shape(c);
                if (s != 0) shapes[s] = c;
                if (PxIds.Scene == 0 && s != 0) PxIds.Body(new StringBuilder(), c);
            }
            sb.Append("shapes ").Append(shapes.Count).Append(" of ").Append(colliders.Length).Append('\n');
            var pr = vt == 0 || PxIds.Scene == 0 ? 0 : FindPruner(PxIds.Scene, vt, sb);
            if (pr == 0) { sb.Append("pruner -\n"); return; }
            long nodes = PxIds.P(pr + 0x38), payloads = PxIds.P(pr + 0x18), toIndex = PxIds.P(pr + 0x20);
            var root = (int)PxIds.U(pr + 0x40);
            sb.Append("pruner root ").Append(root).Append(" count ").Append(PxIds.U(pr + 0x44))
              .Append(" built ").Append(PxIds.U(pr + 0xe8) & 0xff).Append(" pool ").Append(PxIds.U(pr + 0x10)).Append('\n');
            var leaves = new List<(int, long, long)>();
            var stack = new Stack<int>();
            if (root >= 0) stack.Push(root);
            while (stack.Count > 0)
            {
                var i = stack.Pop();
                var w = PxIds.Bytes(nodes + 40L * i, 40);
                if (w == null) { sb.Append("bad ").Append(i).Append('\n'); continue; }
                int c1 = BitConverter.ToInt32(w, 0x18), c2 = BitConverter.ToInt32(w, 0x1c), parent = BitConverter.ToInt32(w, 0x20);
                int height = BitConverter.ToUInt16(w, 0x24), flags = BitConverter.ToUInt16(w, 0x26);
                sb.Append("n ").Append(i).Append(' ').Append(c1).Append(' ').Append(c2).Append(' ').Append(parent)
                  .Append(' ').Append(height).Append(' ').Append(flags.ToString("x"));
                for (int k = 0; k < 6; k++) sb.Append(' ').Append(BitConverter.ToUInt32(w, 4 * k).ToString("x8"));
                sb.Append('\n');
                if ((flags & 4) != 0)
                {
                    var p = payloads + 16L * PxIds.U(toIndex + 4L * c1);
                    leaves.Add((i, PxIds.P(p), PxIds.P(p + 8)));
                }
                else
                {
                    stack.Push(c2);
                    stack.Push(c1);
                }
            }
            long delta = BestDelta(leaves, shapes);
            sb.Append("delta ").Append(delta).Append('\n');
            foreach (var (i, d0, d1) in leaves)
            {
                sb.Append("leaf ").Append(i).Append(' ').Append(d0.ToString("x")).Append(' ').Append(d1.ToString("x"));
                if (!shapes.TryGetValue(d0 - delta, out var c)) { sb.Append(" ?\n"); continue; }
                var t = c.transform;
                var path = t.name;
                for (var q = t.parent; q != null; q = q.parent) path = q.name + "/" + path;
                sb.Append(' ').Append(c.GetType().Name).Append(' ').Append(c.gameObject.layer).Append(' ').Append(c.isTrigger ? 1 : 0)
                  .Append(' ').Append(SceneDump.Owner(c)).Append(' ').Append(path.Replace(' ', '_')).Append('\n');
            }
        }

        /// The offset between a payload's shape word and the NpShape the Collider holds.
        private static long BestDelta(List<(int, long, long)> leaves, Dictionary<long, Collider> shapes)
        {
            long best = 0;
            int bestHits = -1;
            for (long d = -0x100; d <= 0x100; d += 8)
            {
                int hits = 0;
                for (int k = 0; k < leaves.Count && k < 200; k++) if (shapes.ContainsKey(leaves[k].Item2 - d)) hits++;
                if (hits > bestHits) { bestHits = hits; best = d; }
            }
            return best;
        }
    }
}
