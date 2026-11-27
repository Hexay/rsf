using System;
using System.IO;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// RSF_COLLPOSE_IN / RSF_COLLPOSE_OUT: a prefab's colliders as Unity and the static pruner place them,
    /// from the prefab's own GameObject chain (docs/physics/PHYSICS.md § Static tree bounds). Each input
    /// line is `prefab-path px py pz qx qy qz qw` (f32 hex): the prefab is instantiated there
    /// (GameManager.CreatePrefab, inactive entities never spawned), synced, and one output line written per
    /// collider in GetComponentsInChildren(true) order: `c <type> <layer> <trigger><enabled><active>
    /// <transform.position×3> <rotation×4> <lossyScale×3> <bounds.center×3> <bounds.extents×3> <leaf box×6 | ->`,
    /// all f32 hex; a `p <index> <path>` line heads each prefab. A line with a second pose (7 more words) then
    /// moves the root there (SetPositionAndRotation, a transform sync: the pruner's update path) and writes
    /// the colliders again under an `m <index>` line. The instance is destroyed after. RSF_COLLPOSE_ENABLE=1
    /// enables every disabled collider before the first sync, as BallistaGun does its playerServerCollider.
    /// </summary>
    internal static class ColliderPoseOracle
    {
        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_COLLPOSE_OUT"));

        public static void Run()
        {
            var output = Environment.GetEnvironmentVariable("RSF_COLLPOSE_OUT");
            var lines = File.ReadAllLines(Environment.GetEnvironmentVariable("RSF_COLLPOSE_IN"));
            var enable = Environment.GetEnvironmentVariable("RSF_COLLPOSE_ENABLE") == "1";
            var sb = new StringBuilder();
            for (int n = 0; n < lines.Length; n++)
            {
                var f = lines[n].Split(' ');
                var path = f[0].Replace("%20", " ");
                var v = new float[7];
                for (int k = 0; k < 7; k++) v[k] = BitConverter.ToSingle(BitConverter.GetBytes(Convert.ToUInt32(f[k + 1], 16)), 0);
                sb.Append("p ").Append(n).Append(' ').Append(f[0]).Append('\n');
                var go = GameManager.server.CreatePrefab(path, new Vector3(v[0], v[1], v[2]), new Quaternion(v[3], v[4], v[5], v[6]), true);
                if (go == null) { sb.Append("missing\n"); continue; }
                if (enable) foreach (var c in go.GetComponentsInChildren<Collider>(true)) c.enabled = true;
                Physics.SyncTransforms();
                Case(sb, go);
                if (f.Length >= 15)
                {
                    for (int k = 0; k < 7; k++) v[k] = BitConverter.ToSingle(BitConverter.GetBytes(Convert.ToUInt32(f[k + 8], 16)), 0);
                    go.transform.SetPositionAndRotation(new Vector3(v[0], v[1], v[2]), new Quaternion(v[3], v[4], v[5], v[6]));
                    Physics.SyncTransforms();
                    // a query flushes the pruner's pending moves (NpScene flushQueryUpdates); the sync alone leaves the old leaf
                    Physics.Raycast(new Vector3(0f, -9000f, 0f), Vector3.down, 1f);
                    sb.Append("m ").Append(n).Append('\n');
                    Case(sb, go);
                }
                UnityEngine.Object.DestroyImmediate(go);
                Physics.SyncTransforms();
            }
            File.WriteAllText(output, sb.ToString());
            File.WriteAllText(output + ".done", lines.Length.ToString());
            Debug.Log($"[rsf-truth] collider pose oracle answered {lines.Length} prefabs");
        }

        private static void Case(StringBuilder sb, GameObject go)
        {
            var log = new StringBuilder();
            var snap = PxPruner.Snapshot(log, out var nodes, out var leaves);
            var leafOf = new System.Collections.Generic.Dictionary<Collider, int>();
            if (snap) foreach (var kv in leaves) if (kv.Value != null) leafOf[kv.Value] = kv.Key;
            foreach (var c in go.GetComponentsInChildren<Collider>(true))
            {
                var t = c.transform;
                sb.Append("c ").Append(c.GetType().Name).Append(' ').Append(c.gameObject.layer).Append(' ')
                    .Append(c.isTrigger ? 1 : 0).Append(c.enabled ? 1 : 0).Append(c.gameObject.activeInHierarchy ? 1 : 0);
                V(sb, t.position); var q = t.rotation; F(sb, q.x); F(sb, q.y); F(sb, q.z); F(sb, q.w);
                V(sb, t.lossyScale);
                var b = c.bounds; V(sb, b.center); V(sb, b.extents);
                if (leafOf.TryGetValue(c, out var i)) foreach (var w in nodes[i].Box) sb.Append(' ').Append(w.ToString("x8"));
                else sb.Append(" -");
                sb.Append('\n');
            }
        }

        private static void F(StringBuilder sb, float v) => sb.Append(' ').Append(((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8"));

        private static void V(StringBuilder sb, Vector3 v) { F(sb, v.x); F(sb, v.y); F(sb, v.z); }
    }
}
