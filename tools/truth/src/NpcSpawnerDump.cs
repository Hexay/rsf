using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// What <c>NPCSpawner.PostSpawnProcess</c> hands an NPC on a moving root (CargoDump's `spawnGroups`):
    /// `$infoZone` (<c>VirtualInfoZone</c>: its points as <c>AIInformationZone.AddInitialPoints</c>
    /// registers them once the layout is active) and `$astar` (<c>AStarGraph</c>, an index into the
    /// file's `astarGraphs`: `BasePath.nodes` with `linked` as node indices). Poses are chains under
    /// the root (HeliDump.ChainOf), floats hex bits.
    /// </summary>
    internal static class NpcSpawnerDump
    {
        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        /// <summary><paramref name="layout"/>: the switched root, whose own `activeSelf` is not counted.</summary>
        public static void Add(SortedDictionary<string, object> rec, NPCSpawner s, Transform layout, Transform root, List<BasePath> graphs)
        {
            rec["$infoZone"] = s.VirtualInfoZone != null ? Zone(s.VirtualInfoZone, layout, root) : null;
            rec["$astar"] = null;
            if (s.AStarGraph == null) return;
            if (!graphs.Contains(s.AStarGraph)) graphs.Add(s.AStarGraph);
            rec["$astar"] = graphs.IndexOf(s.AStarGraph);
        }

        public static List<object> Graphs(List<BasePath> graphs, Transform root)
        {
            var list = new List<object>();
            foreach (var g in graphs)
            {
                var nodes = new List<object>();
                foreach (var n in g.nodes)
                {
                    if (n == null) { nodes.Add(null); continue; }
                    var linked = new List<object>();
                    foreach (var l in n.linked) linked.Add(l != null ? g.nodes.IndexOf(l) : -1);
                    var nr = Out.Obj();
                    nr["chain"] = HeliDump.ChainOf(n.transform, root);
                    nr["linked"] = linked;
                    nodes.Add(nr);
                }
                var rec = Out.Obj();
                rec["name"] = g.name;
                rec["nodes"] = nodes;
                list.Add(rec);
            }
            return list;
        }

        private static bool ActiveUnder(Transform t, Transform layout)
        {
            for (var n = t; n != null && n != layout; n = n.parent)
                if (!n.gameObject.activeSelf) return false;
            return true;
        }

        private static object Zone(AIInformationZone z, Transform layout, Transform root)
        {
            var covers = new List<AICoverPoint>(z.coverPoints);
            foreach (var c in z.GetComponentsInChildren<AICoverPoint>(true))
                if (ActiveUnder(c.transform, layout) && !covers.Contains(c)) covers.Add(c);
            var moves = new List<AIMovePoint>(z.movePoints);
            foreach (var m in z.GetComponentsInChildren<AIMovePoint>(true))
                if (!moves.Contains(m)) moves.Add(m);
            var paths = z.paths.Count;
            foreach (var p in z.GetComponentsInChildren<AIMovePointPath>(true))
                if (ActiveUnder(p.transform, layout)) paths++;

            var rec = Out.Obj();
            rec["name"] = z.name;
            rec["chain"] = HeliDump.ChainOf(z.transform, root);
            rec["active"] = ActiveUnder(z.transform, layout) && z.enabled;
            rec["virtual"] = z.Virtual;
            rec["shouldSleepAI"] = z.ShouldSleepAI;
            rec["terrainY"] = z.SetMovePointTerrainYOnEnable;
            rec["grid"] = z.GetComponent<AIInformationGrid>() != null;
            rec["wakes"] = root.GetComponentsInChildren<WakeAIZ>(true).Length;
            rec["paths"] = paths;
            var ml = new List<object>();
            foreach (var m in moves)
            {
                if (m == null) { ml.Add(null); continue; }
                var look = new List<object>();
                if (m.LookAtPoints != null)
                    foreach (var l in m.LookAtPoints) look.Add(l != null ? HeliDump.ChainOf(l, root) : null);
                var mr = Out.Obj();
                mr["chain"] = HeliDump.ChainOf(m.transform, root);
                mr["radius"] = H(m.radius);
                mr["waitTime"] = H(m.WaitTime);
                mr["lookAtPoints"] = look;
                mr["active"] = m.transform.parent.gameObject.activeSelf;
                ml.Add(mr);
            }
            rec["movePoints"] = ml;
            var cl = new List<object>();
            foreach (var c in covers)
            {
                if (c == null) { cl.Add(null); continue; }
                var cr = Out.Obj();
                cr["chain"] = HeliDump.ChainOf(c.transform, root);
                cr["coverDot"] = H(c.coverDot);
                cl.Add(cr);
            }
            rec["coverPoints"] = cl;
            return rec;
        }
    }
}
