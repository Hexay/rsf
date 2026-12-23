using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// monumentzones.json: every <c>AIInformationZone</c> of each placeable world prefab (MonumentTriggerDump's list)
    /// with its points as the prefab stores them: <c>nodes</c> is the prefab's transform tree cut to what the records
    /// name (parent first, node 0 the root; local pose, <c>activeSelf</c>), so a placement composes them as Unity does.
    /// Zones and points in GetComponentsInChildren(includeInactive) order; <c>entrances</c> / <c>links</c>: the
    /// <c>DungeonBaseInfo</c> / <c>DungeonBaseLink</c> nodes SetupAI merges zones by. An entity's own zones are
    /// npcs.json's <c>entityZones</c>.
    /// </summary>
    internal static class MonumentZoneDump
    {
        public static bool Selected => Out.Only == null || Out.Only.Contains("monumentzones");

        private sealed class Nodes
        {
            public readonly List<object> List = new List<object>();
            private readonly Dictionary<Transform, int> _index = new Dictionary<Transform, int>();
            private readonly Transform _root;
            private readonly Ser _ser;

            public Nodes(Transform root, Ser ser)
            {
                _root = root;
                _ser = ser;
                Of(root);
            }

            public int Of(Transform t)
            {
                if (t == null || !t.IsChildOf(_root)) return -1;
                if (_index.TryGetValue(t, out var i)) return i;
                var parent = t == _root ? -1 : Of(t.parent);
                _index[t] = List.Count;
                List.Add(new SortedDictionary<string, object>
                {
                    ["parent"] = parent, ["name"] = t.name, ["active"] = t.gameObject.activeSelf,
                    ["position"] = _ser.Value(t.localPosition), ["rotation"] = _ser.Value(t.localRotation), ["scale"] = _ser.Value(t.localScale),
                });
                return List.Count - 1;
            }
        }

        public static void Zones(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var prefabs = new List<object>();
            var failed = new List<object>();
            var paths = MonumentTriggerDump.WorldPrefabs();
            foreach (var path in paths)
            {
                var go = Game.Prefab(path);
                if (go == null)
                {
                    failed.Add(path);
                    continue;
                }
                var rec = Prefab(ser, path, go.transform);
                MonumentTriggerDump.Drop(path);
                if (rec != null) prefabs.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["scanned"] = paths.Count;
            tree["failed"] = failed;
            o.Write("monumentzones.json", tree, prefabs.Count);
        }

        private static object Prefab(Ser ser, string path, Transform root)
        {
            var nodes = new Nodes(root, ser);
            var zones = new List<object>();
            foreach (var z in root.GetComponentsInChildren<AIInformationZone>(true))
                if (z.GetComponentInParent<BaseEntity>(true) == null) zones.Add(Zone(ser, nodes, z));
            var entrances = Where<DungeonBaseInfo>(nodes, root);
            var links = Where<DungeonBaseLink>(nodes, root);
            if (zones.Count == 0 && entrances.Count == 0 && links.Count == 0) return null;
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = StringPool.Get(path);
            rec["nodes"] = nodes.List;
            rec["zones"] = zones;
            rec["entrances"] = entrances;
            rec["links"] = links;
            return rec;
        }

        private static List<object> Where<T>(Nodes nodes, Transform root) where T : Component
        {
            var found = new List<object>();
            foreach (var c in root.GetComponentsInChildren<T>(true)) found.Add(nodes.Of(c.transform));
            return found;
        }

        private static string Host(Component c)
        {
            var e = c.GetComponentInParent<BaseEntity>(true);
            return e != null ? e.PrefabName : null;
        }

        private static object Zone(Ser ser, Nodes nodes, AIInformationZone z)
        {
            var allMoves = z.GetComponentsInChildren<AIMovePoint>(true);
            var moves = new List<object>();
            foreach (var m in allMoves)
            {
                var look = new List<object>();
                if (m.LookAtPoints != null)
                    foreach (var l in m.LookAtPoints) look.Add(nodes.Of(l));
                moves.Add(new SortedDictionary<string, object>
                {
                    ["node"] = nodes.Of(m.transform), ["radius"] = m.radius, ["waitTime"] = m.WaitTime, ["lookAtPoints"] = look, ["$entity"] = Host(m),
                });
            }
            var covers = new List<object>();
            foreach (var c in z.GetComponentsInChildren<AICoverPoint>(true))
                covers.Add(new SortedDictionary<string, object> { ["node"] = nodes.Of(c.transform), ["coverDot"] = c.coverDot, ["$entity"] = Host(c) });
            var paths = new List<object>();
            foreach (var p in z.GetComponentsInChildren<AIMovePointPath>(true))
            {
                var points = new List<object>();
                foreach (var pt in p.Points) points.Add(System.Array.IndexOf(allMoves, pt));
                paths.Add(new SortedDictionary<string, object> { ["node"] = nodes.Of(p.transform), ["loopMode"] = p.LoopMode.ToString(), ["points"] = points });
            }
            var grid = z.GetComponent<AIInformationGrid>();
            var rec = Out.Obj();
            rec["node"] = nodes.Of(z.transform);
            rec["enabled"] = z.enabled;
            rec["bounds"] = ser.Value(z.bounds);
            rec["virtual"] = z.Virtual;
            rec["shouldSleepAI"] = z.ShouldSleepAI;
            rec["terrainYOnEnable"] = z.SetMovePointTerrainYOnEnable;
            rec["serializedPoints"] = z.movePoints.Count + z.coverPoints.Count + z.paths.Count;
            rec["gridCellSize"] = grid != null ? (object)grid.CellSize : null;
            // Init's Encapsulate order, moves and covers mixed
            rec["gridPoints"] = grid != null ? z.GetComponentsInChildren<AIPoint>(true).Select(p => (object)nodes.Of(p.transform)).ToList() : null;
            rec["movePoints"] = moves;
            rec["coverPoints"] = covers;
            rec["paths"] = paths;
            return rec;
        }
    }
}
