using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_PXORDER_TSV=1 (with RSF_TAP_PXCENSUS=1): every map placement's static colliders (PxOrderTap's
    /// filter), ranked by RigidSim ID within the placement, keyed by the raw asset's (FileSystem.LoadPrefab)
    /// m_Children path and m_Component index. pxorder.tsv: `prefab sib comp rank names`, one rank over every
    /// placement's colliders (they differ in which exist, as biome variants do, never in order); prefabs whose
    /// asset LoadPrefab can't return after boot (monuments, dungeon cells) go to pxorder-runtime.tsv, keyed by
    /// runtime indices; pxorder-variants.tsv: every placement of a prefab whose placements' orders conflict.
    /// A runtime node or component maps to the asset's by name (type) and occurrence among its siblings.
    /// </summary>
    internal static class PxOrderTruth
    {
        private sealed class Row
        {
            public string Sib, Names;
            public int Comp, Rank;
            public bool Matched;
            public string Key => Sib + "\t" + Comp + "\t" + Rank + "\t" + Names;
        }

        private sealed class Placement
        {
            public Transform Root;
            public Vector3 At;
            public List<Row> Rows;
        }

        public static void Write(string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_PXORDER_TSV") != "1") return;
            var byPath = new Dictionary<string, List<Placement>>(StringComparer.Ordinal);
            var roots = new HashSet<Transform>();
            foreach (var c in UnityEngine.Object.FindObjectsByType<Collider>(FindObjectsSortMode.None))
            {
                var root = PxOrderTap.PlacementRoot(c.transform);
                if (root != null) roots.Add(root);
            }
            var assets = new Dictionary<string, GameObject>(StringComparer.Ordinal);
            var noRid = 0;
            foreach (var root in roots)
            {
                var cols = PxOrderTap.Statics(root);
                if (cols.Count == 0) continue;
                if (!assets.TryGetValue(root.name, out var asset)) assets[root.name] = asset = FileSystem.LoadPrefab(root.name);
                var rows = new List<Row>();
                foreach (var c in cols.OrderBy(PxIds.Rid))
                    if (PxIds.Rid(c) < 0) noRid++;
                    else rows.Add(Map(c, root, asset, rows.Count));
                rows.Sort((a, b) => string.CompareOrdinal(SortKey(a), SortKey(b)));
                if (!byPath.TryGetValue(root.name, out var list)) byPath[root.name] = list = new List<Placement>();
                list.Add(new Placement { Root = root, At = root.position, Rows = rows });
            }
            var agree = new StringBuilder("# prefab\tsib\tcomp\trank\tnames\n");
            var runtime = new StringBuilder(agree.ToString());
            var vary = new StringBuilder("# prefab\tplacement\tx\ty\tz\tsib\tcomp\trank\tnames\n");
            int nAgree = 0, nSubset = 0, nConflict = 0, nRuntime = 0;
            foreach (var path in byPath.Keys.OrderBy(p => p, StringComparer.Ordinal))
            {
                var places = byPath[path].OrderBy(p => p.At.x).ThenBy(p => p.At.y).ThenBy(p => p.At.z).ToList();
                var id = StringPool.Get(path);
                var noAsset = assets[path] == null;
                var union = places.All(p => p.Rows.All(r => r.Matched != noAsset)) ? Union(places) : null;
                if (union != null)
                {
                    if (noAsset) nRuntime++;
                    else if (places.Any(p => p.Rows.Count != union.Count)) nSubset++;
                    else nAgree++;
                    foreach (var r in union) (noAsset ? runtime : agree).Append(id).Append('\t').Append(r.Key).Append('\n');
                    continue;
                }
                nConflict++;
                for (int i = 0; i < places.Count; i++)
                {
                    var at = places[i].At;
                    foreach (var r in places[i].Rows)
                        vary.Append(id).Append('\t').Append(i).Append('\t').Append(at.x.ToString("R")).Append('\t')
                            .Append(at.y.ToString("R")).Append('\t').Append(at.z.ToString("R")).Append('\t')
                            .Append(r.Matched ? r.Sib : "?" + r.Sib).Append('\t').Append(r.Comp).Append('\t').Append(r.Rank)
                            .Append('\t').Append(r.Names).Append('\n');
                }
            }
            File.WriteAllText(Path.Combine(dir, "pxorder.tsv"), agree.ToString());
            File.WriteAllText(Path.Combine(dir, "pxorder-runtime.tsv"), runtime.ToString());
            File.WriteAllText(Path.Combine(dir, "pxorder-variants.tsv"), vary.ToString());
            Debug.Log($"[rsf-tap] pxorder: {roots.Count} placements; prefabs: {nAgree} agree, {nSubset} differ only in which colliders exist, {nRuntime} runtime-keyed, {nConflict} conflict; {noRid} colliders without a RigidSim ID left out");
        }

        // One order over every placement's keys, from each placement's rid order (Kahn, ties by key); null on a cycle.
        private static List<Row> Union(List<Placement> places)
        {
            var rows = new SortedDictionary<string, Row>(StringComparer.Ordinal);
            var after = new Dictionary<string, HashSet<string>>();
            var indeg = new Dictionary<string, int>();
            foreach (var p in places)
            {
                var byRank = p.Rows.OrderBy(r => r.Rank).ToList();
                foreach (var r in byRank)
                    if (!rows.ContainsKey(SortKey(r))) { rows[SortKey(r)] = r; after[SortKey(r)] = new HashSet<string>(); indeg[SortKey(r)] = 0; }
                for (int i = 1; i < byRank.Count; i++)
                    if (after[SortKey(byRank[i - 1])].Add(SortKey(byRank[i]))) indeg[SortKey(byRank[i])]++;
            }
            var ready = new SortedSet<string>(indeg.Where(kv => kv.Value == 0).Select(kv => kv.Key), StringComparer.Ordinal);
            var order = new List<Row>();
            while (ready.Count > 0)
            {
                var k = ready.Min;
                ready.Remove(k);
                var r = rows[k];
                order.Add(new Row { Sib = r.Sib, Comp = r.Comp, Rank = order.Count, Names = r.Names, Matched = true });
                foreach (var n in after[k])
                    if (--indeg[n] == 0) ready.Add(n);
            }
            if (order.Count != rows.Count) return null;
            order.Sort((a, b) => string.CompareOrdinal(SortKey(a), SortKey(b)));
            return order;
        }

        private static string SortKey(Row r) => r.Sib + "\t" + r.Comp.ToString("D4");

        // `?`-prefixed sib (variants file) = a runtime node or component the asset lacks; runtime indices then.
        private static Row Map(Collider c, Transform root, GameObject asset, int rank)
        {
            var chain = new List<Transform>();
            for (var t = c.transform; t != root; t = t.parent) chain.Add(t);
            chain.Reverse();
            var sib = new List<string>();
            var names = new List<string>();
            var matched = asset != null;
            var a = asset != null ? asset.transform : null;
            foreach (var t in chain)
            {
                names.Add(t.name);
                var ac = matched ? AssetChild(t, a) : null;
                matched &= ac != null;
                sib.Add((matched ? ac.GetSiblingIndex() : t.GetSiblingIndex()).ToString());
                a = ac;
            }
            var comp = matched ? AssetComponent(c, a) : -1;
            matched &= comp >= 0;
            if (!matched) comp = Array.IndexOf(c.GetComponents<Component>(), c);
            return new Row
            {
                Sib = sib.Count == 0 ? "-" : string.Join("/", sib),
                Comp = comp,
                Rank = rank,
                Names = (names.Count == 0 ? "-" : string.Join("/", names)) + "#" + c.GetType().Name,
                Matched = matched,
            };
        }

        private static Transform AssetChild(Transform t, Transform assetParent)
        {
            var nth = Occurrence(t.parent, t, x => x.name == t.name);
            for (int i = 0, seen = 0; i < assetParent.childCount; i++)
            {
                var ac = assetParent.GetChild(i);
                if (ac.name == t.name && seen++ == nth) return ac;
            }
            return null;
        }

        private static int Occurrence(Transform parent, Transform t, Func<Transform, bool> same)
        {
            int n = 0;
            for (int i = 0; i < parent.childCount; i++)
            {
                var x = parent.GetChild(i);
                if (x == t) return n;
                if (same(x)) n++;
            }
            return -1;
        }

        private static int AssetComponent(Component c, Transform asset)
        {
            var type = c.GetType();
            var nth = c.GetComponents<Component>().Where(x => x != null && x.GetType() == type).ToList().IndexOf(c);
            var all = asset.GetComponents<Component>();
            for (int i = 0, seen = 0; i < all.Length; i++)
                if (all[i] != null && all[i].GetType() == type && seen++ == nth) return i;
            return -1;
        }
    }
}
