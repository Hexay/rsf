using System;
using System.Collections.Generic;
using System.Text;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_PXORDER=N (with RSF_TAP_PXCENSUS=1): up to N map placements, one per prefab path, whose static
    /// colliders mix triggers and solids over 3+ colliders. Each gets a `place` line and, per collider in
    /// GetComponentsInChildren order, an `order` line with its RigidSim ID, sibling-index path and component
    /// index. Ascending rids in that order mean Unity creates statics in it (research/vehicles/car-sim.md § (d)).
    /// </summary>
    internal static class PxOrderTap
    {
        public static void Append(StringBuilder sb)
        {
            if (!int.TryParse(Environment.GetEnvironmentVariable("RSF_TAP_PXORDER"), out var max) || max <= 0) return;
            var roots = new Dictionary<string, Transform>(StringComparer.Ordinal);
            foreach (var c in UnityEngine.Object.FindObjectsByType<Collider>(FindObjectsSortMode.None))
            {
                var root = PlacementRoot(c.transform);
                if (root != null && !roots.ContainsKey(root.name)) roots[root.name] = root;
            }
            var paths = new List<string>(roots.Keys);
            paths.Sort(StringComparer.Ordinal);
            var done = 0;
            foreach (var path in paths)
            {
                if (done >= max) break;
                var root = roots[path];
                var cols = Statics(root);
                int trig = 0;
                foreach (var c in cols) if (c.isTrigger) trig++;
                if (cols.Count < 3 || trig == 0 || trig == cols.Count) continue;
                done++;
                var rids = new List<long>();
                foreach (var c in cols) rids.Add(PxIds.Rid(c));
                var mono = true;
                for (int i = 1; i < rids.Count; i++) mono &= rids[i] > rids[i - 1];
                var p = root.position;
                sb.Append("place ").Append(StringPool.Get(path)).Append(' ').Append(path).Append(" at ")
                  .Append(p.x.ToString("R")).Append(' ').Append(p.y.ToString("R")).Append(' ').Append(p.z.ToString("R"))
                  .Append(" colliders ").Append(cols.Count).Append(" triggers ").Append(trig).Append(" ascending ").Append(mono ? "yes" : "no").Append('\n');
                for (int i = 0; i < cols.Count; i++)
                {
                    var c = cols[i];
                    sb.Append("order ").Append(i).Append(" rid ").Append(rids[i]).Append(c.isTrigger ? " trigger" : " solid")
                      .Append(" L").Append(c.gameObject.layer).Append(' ').Append(c.GetType().Name)
                      .Append(" sib ").Append(SiblingPath(c.transform, root)).Append(" comp ").Append(ComponentIndex(c))
                      .Append(' ').Append(c.name).Append('\n');
                }
            }
        }

        /// <summary>The placement's enabled static colliders, in GetComponentsInChildren order.</summary>
        public static List<Collider> Statics(Transform root)
        {
            var cols = new List<Collider>();
            foreach (var c in root.GetComponentsInChildren<Collider>(false))
                if (c.enabled && c.attachedRigidbody == null && c.GetComponentInParent<BaseEntity>() == null) cols.Add(c);
            return cols;
        }

        // Rust names a spawned prefab instance by its asset path.
        public static Transform PlacementRoot(Transform t)
        {
            for (; t != null; t = t.parent)
                if (t.name.StartsWith("assets/", StringComparison.Ordinal)) return t;
            return null;
        }

        private static string SiblingPath(Transform t, Transform root)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.GetSiblingIndex().ToString());
            parts.Reverse();
            return parts.Count == 0 ? "-" : string.Join("/", parts);
        }

        private static int ComponentIndex(Component c)
        {
            var all = c.GetComponents<Component>();
            return Array.IndexOf(all, c);
        }
    }
}
