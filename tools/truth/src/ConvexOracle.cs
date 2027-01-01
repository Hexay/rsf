using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using UnityEngine;
using ActorShapes = Rsf.Tap.PxShapes;

namespace Rsf.Truth
{
    /// <summary>
    /// RSF_CONVEX_OUT: vanilla's cooked hulls and rays at its placed convex MeshColliders, for `rsf-physx hull-check`
    /// (docs/physics/ORACLE.md § Convex cooking). Lines, floats as f32 hex:
    /// `h id name word aabb×6 com×3 internal×4 np (plane×4 word)×np nv xyz×nv index`, a PxConvexMesh once;
    /// `c n h layer position×3 rotation×4 lossyScale×3 geometry×7 owner path`, a placed collider (geometry: PxMeshScale);
    /// `r n origin×3 direction×3 max - | distance point×3 normal×3`, Collider.Raycast; `p` the same through
    /// Physics.Raycast (every layer, no triggers), ending in the n of the collider it hit, `*` for one without a `c` line;
    /// `m h name options vertices prefab path`, a prefab's convex mesh cooked afresh on a body of its own; h `-`: no shape.
    /// </summary>
    internal static class ConvexOracle
    {
        private const int PerMesh = 8, Rays = 16, SceneRays = 4;
        /// Every collider below it is cast at (our hull was furthest off there).
        private const string Whole = "ferry_terminal";

        private static readonly Dictionary<long, int> Ids = new Dictionary<long, int>();
        private static StreamWriter _out;
        private static uint _seed = 1;

        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_CONVEX_OUT"));

        public static void Run()
        {
            var output = Environment.GetEnvironmentVariable("RSF_CONVEX_OUT");
            var done = "ok";
            using (_out = new StreamWriter(output))
            {
                try { done = $"ok {Placed()} placed, {Fresh()} cooked afresh, {Ids.Count} hulls"; }
                catch (Exception ex) { done = "FAILED " + ex; }
            }
            File.WriteAllText(output + ".done", done);
            Debug.Log("[rsf-truth] convex oracle: " + done);
        }

        private static int Placed()
        {
            Physics.SyncTransforms();
            var all = new List<KeyValuePair<string, MeshCollider>>();
            foreach (var c in UnityEngine.Object.FindObjectsByType<MeshCollider>(FindObjectsSortMode.None))
                if (c.convex && c.enabled && !c.isTrigger && c.sharedMesh != null) all.Add(new KeyValuePair<string, MeshCollider>(PathOf(c.transform) + c.transform.position.ToString("F4"), c));
            all.Sort((a, b) => string.CompareOrdinal(a.Key, b.Key));
            var used = new Dictionary<int, int>();
            var index = new Dictionary<Collider, int>();
            foreach (var kv in all)
            {
                var id = kv.Value.sharedMesh.GetInstanceID();
                used.TryGetValue(id, out var n);
                if (n >= PerMesh && !kv.Key.Contains(Whole)) continue;
                used[id] = n + 1;
                index[kv.Value] = index.Count;
            }
            foreach (var kv in index) Collider(kv.Value, (MeshCollider)kv.Key);
            foreach (var kv in index) Cast(kv.Value, (MeshCollider)kv.Key, index);
            return index.Count;
        }

        private static void Collider(int n, MeshCollider c)
        {
            var t = c.transform;
            var shape = ShapeOf(c);
            var geom = shape == 0 ? new uint[ActorShapes.GeomWords] : ActorShapes.Sret(shape, 0x50, ActorShapes.GeomWords);
            var hull = HullId(shape == 0 ? 0 : ActorShapes.ConvexMesh(geom), c.sharedMesh);
            var sb = new StringBuilder($"c {n} {hull} {c.gameObject.layer}");
            DropOracle.V(sb, t.position); DropOracle.Q(sb, t.rotation); DropOracle.V(sb, t.lossyScale);
            for (int i = 1; i <= 7; i++) sb.Append(' ').Append(geom[i].ToString("x8"));
            _out.WriteLine(sb.Append(' ').Append(SceneDump.Owner(c)).Append(' ').Append(PathOf(t)));
        }

        /// The collider's NpShape: its own static actor's, else the one on its body whose userData names it.
        private static long ShapeOf(Collider c)
        {
            var rb = c.attachedRigidbody;
            if (rb == null) return PxShapes.Shape(c);
            var actor = PxIds.Actor(rb);
            if (actor == 0) return 0;
            var native = PxIds.Native(c);
            foreach (var s in ActorShapes.List(actor))
                if (PxIds.P(s + 16) == native) return s;
            return 0;
        }

        private static void Cast(int n, MeshCollider c, Dictionary<Collider, int> index)
        {
            var b = c.bounds;
            var max = 2f * b.extents.magnitude + 2f;
            for (int i = 0; i < Rays; i++)
            {
                var at = b.center + Vector3.Scale(b.extents, new Vector3(Next(), Next(), Next()));
                var dir = new Vector3(Next(), Next(), Next());
                if (dir.sqrMagnitude < 0.01f) dir = Vector3.down;
                var ray = new Ray(at - dir.normalized * (b.extents.magnitude + 1f), dir);
                var hit = c.Raycast(ray, out var h, max);
                _out.WriteLine(Answer("r", n, ray, max, hit, h));
                if (i >= SceneRays) continue;
                hit = Physics.Raycast(ray, out h, max, ~0, QueryTriggerInteraction.Ignore);
                var line = Answer("p", n, ray, max, hit, h);
                _out.WriteLine(hit ? line + " " + (index.TryGetValue(h.collider, out var k) ? k.ToString() : "*") : line);
            }
        }

        private static string Answer(string tag, int n, Ray ray, float max, bool hit, RaycastHit h)
        {
            var sb = new StringBuilder(tag).Append(' ').Append(n);
            DropOracle.V(sb, ray.origin); DropOracle.V(sb, ray.direction); DropOracle.F4(sb, max);
            if (!hit) return sb.Append(" -").ToString();
            DropOracle.F4(sb, h.distance); DropOracle.V(sb, h.point); DropOracle.V(sb, h.normal);
            return sb.ToString();
        }

        /// -1..1 (a 32-bit LCG, so a second run casts the same rays).
        private static float Next()
        {
            _seed = _seed * 1664525u + 1013904223u;
            return (_seed >> 8) / 8388608f - 1f;
        }

        private static int Fresh()
        {
            var paths = new SortedSet<string>(StringComparer.Ordinal);
            foreach (var p in GameManifest.Current.prefabProperties) if (p.name.EndsWith(".prefab", StringComparison.Ordinal)) paths.Add(p.name);
            foreach (var e in Game.Entities()) paths.Add(e.Key);
            var seen = new HashSet<(int, int)>();
            foreach (var path in paths)
            {
                var go = Game.Prefab(path);
                if (go == null) continue;
                foreach (var c in go.GetComponentsInChildren<MeshCollider>(true))
                {
                    var mesh = c.sharedMesh;
                    if (!c.convex || mesh == null || !seen.Add((mesh.GetInstanceID(), (int)c.cookingOptions))) continue;
                    _out.WriteLine($"m {Cook(mesh, c.cookingOptions)} {Name(mesh.name)} {(int)c.cookingOptions} {mesh.vertexCount} {Name(path)} {PathOf(c.transform)}");
                }
            }
            return seen.Count;
        }

        private static string Cook(Mesh mesh, MeshColliderCookingOptions options)
        {
            var go = new GameObject("rsf-convex");
            try
            {
                go.transform.position = new Vector3(0f, 900f, 0f);
                var rb = go.AddComponent<Rigidbody>();
                rb.isKinematic = true;
                var c = go.AddComponent<MeshCollider>();
                c.cookingOptions = options;
                c.convex = true;
                c.sharedMesh = mesh;
                Physics.SyncTransforms();
                var shape = ShapeOf(c);
                return HullId(shape == 0 ? 0 : ActorShapes.ConvexMesh(ActorShapes.Sret(shape, 0x50, ActorShapes.GeomWords)), mesh);
            }
            finally { UnityEngine.Object.DestroyImmediate(go); }
        }

        /// The hull's id, its line written the first time; `-` for none. A freed mesh's address can come again, so
        /// an address seen is trusted only while its words still are what was written.
        private static string HullId(long mesh, Mesh src)
        {
            if (mesh == 0) return "-";
            var body = Hull(mesh, src);
            var key = body.GetHashCode() ^ (long)body.Length << 32;
            if (!Ids.TryGetValue(key, out var id))
            {
                Ids[key] = id = Ids.Count;
                _out.WriteLine($"h {id} {body}");
            }
            return id.ToString();
        }

        /// Gu::ConvexHullData, laid out as ConvexHullDump.Hull says.
        private static string Hull(long mesh, Mesh src)
        {
            var word = (uint)PxIds.U(mesh + 0x44);
            int edges = (int)(word & 0x7fff), nv = (int)(word >> 16 & 0xff), np = (int)(word >> 24 & 0xff), ni = 0;
            var polys = PxIds.P(mesh + 0x48);
            var verts = ActorShapes.HullVertices(mesh);
            var sb = new StringBuilder(Name(src.name)).Append(' ').Append(word.ToString("x8"));
            Words(sb, mesh + 0x20, 9);
            Words(sb, mesh + 0x58, 4);
            sb.Append(' ').Append(np);
            Words(sb, polys, 5 * np);
            for (int i = 0; i < np; i++) ni += (int)((uint)PxIds.U(polys + 20 * i + 16) >> 16 & 0xff);
            sb.Append(' ').Append(nv);
            Words(sb, verts, 3 * nv);
            var data8 = verts + 12 * nv + 2 * edges + 3 * nv + ((word & 0x8000) != 0 ? 4 * edges : 0);
            sb.Append(' ');
            foreach (var b in PxIds.Bytes(data8, ni)) sb.Append(b.ToString("x2"));
            return sb.ToString();
        }

        private static void Words(StringBuilder sb, long at, int n)
        {
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)PxIds.U(at + 4 * i)).ToString("x8"));
        }

        private static string Name(string s) => s.Length == 0 ? "-" : s.Replace(' ', '_');

        private static string PathOf(Transform t)
        {
            var s = t.name;
            for (var p = t.parent; p != null; p = p.parent) s = p.name + "/" + s;
            return Name(s);
        }
    }
}
