using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// npcs.json (docs/server/AI.md § Gen1 NPC brains): per NPC prefab its <c>BaseAIBrain</c>
    /// (design filenames, senses/heal/think params), <c>BaseNavigator</c> and agent fields; per
    /// loaded <c>AIInformationZone</c> (world scene, keyed by root path) its box, flags and points:
    /// cover (pose, coverDot), move (pose, radius, WaitTime, look-at points), paths as move-point
    /// indices. Zones come from the world the truth run loaded (SEED/SIZE).
    /// </summary>
    internal static class NpcDump
    {
        public static void Npcs(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var prefabs = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var brain = go != null ? go.GetComponent<BaseAIBrain>() : null;
                if (brain == null) continue;
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["type"] = go.GetComponent<BaseEntity>()?.GetType().Name;
                rec["brainType"] = brain.GetType().Name;
                rec["brain"] = ser.Fields(brain);
                var designs = new List<object>();
                if (brain.Designs != null)
                    foreach (var d in brain.Designs) designs.Add(d != null ? d.Filename : null);
                rec["designs"] = designs;
                rec["defaultDesign"] = brain.DefaultDesignSO != null ? brain.DefaultDesignSO.Filename : null;
                var nav = go.GetComponent<BaseNavigator>();
                rec["navigatorType"] = nav != null ? nav.GetType().Name : null;
                rec["navigator"] = nav != null ? ser.Fields(nav) : null;
                // NPCPlayer navigates over the Gen2 agent (research/ai/human-nav-weapons.md § 2)
                var agent = go.GetComponent<Rust.Ai.Gen2.RustNavMeshAgent>();
                rec["agent"] = agent != null ? ser.Fields(agent) : null;
                rec["agentSettings"] = agent != null ? AgentSettings(ser, agent.agentTypeID) : null;
                prefabs.Add(rec);
            }
            var zones = new List<object>();
            foreach (var z in AIInformationZone.zones)
                if (z != null) zones.Add(Zone(ser, z));
            var dwellings = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var dw = go != null ? go.GetComponent<NPCDwelling>() : null;
                if (dw != null) dwellings.Add(Dwelling(ser, e.Key, e.Value, dw, go.transform));
            }
            var entityZones = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go != null) EntityZones(ser, e.Key, e.Value, go, entityZones);
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["zones"] = zones;
            tree["dwellings"] = dwellings;
            tree["entityZones"] = entityZones;
            o.Write("npcs.json", tree, prefabs.Count + zones.Count + dwellings.Count + entityZones.Count);
        }

        /// <summary>
        /// An entity prefab's own <c>AIInformationZone</c>s and <c>WakeAIZ</c>s (ghost ships, deep sea
        /// islands: they register at spawn), root space; each wake's zones as indices into the
        /// prefab's zone list (Init's <c>zones</c>, else <c>parent.GetComponentInChildren</c>). Also an NPC
        /// prefab's <c>NpcSleepingComponent.componentsToSleep</c> types.
        /// </summary>
        private static void EntityZones(Ser ser, string path, uint id, GameObject go, List<object> outList)
        {
            var root = go.transform;
            var inv = Quaternion.Inverse(root.rotation);
            var zs = go.GetComponentsInChildren<AIInformationZone>(true);
            var ws = go.GetComponentsInChildren<WakeAIZ>(true);
            var sleeper = go.GetComponent<Rust.Ai.Gen2.NpcSleepingComponent>();
            if (zs.Length == 0 && ws.Length == 0 && sleeper == null) return;
            var zones = new List<object>();
            foreach (var z in zs)
                zones.Add(new SortedDictionary<string, object>
                {
                    ["$path"] = VehicleDump.Path(z.transform, null), ["position"] = ser.Value(root.InverseTransformPoint(z.transform.position)),
                    ["rotation"] = ser.Value(inv * z.transform.rotation), ["lossyScale"] = ser.Value(z.transform.lossyScale),
                    ["bounds"] = ser.Value(z.bounds), ["virtual"] = z.Virtual, ["shouldSleepAI"] = z.ShouldSleepAI,
                    ["active"] = z.gameObject.activeInHierarchy && z.enabled,
                });
            var wakes = new List<object>();
            foreach (var w in ws)
            {
                var idx = new List<object>();
                if (w.zones != null && w.zones.Count > 0)
                    foreach (var z in w.zones) idx.Add(System.Array.IndexOf(zs, z));
                else
                    idx.Add(System.Array.IndexOf(zs, (w.transform.parent ?? w.transform).GetComponentInChildren<AIInformationZone>()));
                wakes.Add(new SortedDictionary<string, object>
                {
                    ["$path"] = VehicleDump.Path(w.transform, null), ["position"] = ser.Value(root.InverseTransformPoint(w.transform.position)),
                    ["rotation"] = ser.Value(inv * w.transform.rotation), ["size"] = ser.Value(w.size), ["isBox"] = w.isBox,
                    ["sleepDelaySeconds"] = w.sleepDelaySeconds, ["zones"] = idx,
                });
            }
            var sleep = new List<object>();
            if (sleeper != null)
                foreach (var c in sleeper.componentsToSleep) sleep.Add(c != null ? c.GetType().Name : null);
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = id;
            rec["zones"] = zones;
            rec["wakes"] = wakes;
            rec["componentsToSleep"] = sleeper != null ? sleep : null;
            outList.Add(rec);
        }

        /// <summary>`NavMesh.GetSettingsByID` (the agent's `agentTypeRadius` source; id -1 when unknown).</summary>
        private static object AgentSettings(Ser ser, int id)
        {
            var s = UnityEngine.AI.NavMesh.GetSettingsByID(id);
            var o = Out.Obj();
            o["agentTypeID"] = s.agentTypeID;
            o["agentRadius"] = ser.Value(s.agentRadius);
            o["agentHeight"] = ser.Value(s.agentHeight);
            o["agentClimb"] = ser.Value(s.agentClimb);
            o["agentSlope"] = ser.Value(s.agentSlope);
            return o;
        }

        /// <summary>
        /// An NPCDwelling prefab's <c>movePoints</c> / <c>coverPoints</c> in prefab space, as its
        /// ServerInit hands them to <c>AIInformationZone.AddDynamicAIPoints</c>.
        /// </summary>
        private static object Dwelling(Ser ser, string path, uint id, NPCDwelling dw, Transform root)
        {
            var inv = Quaternion.Inverse(root.rotation);
            object Pos(Vector3 p) => ser.Value(root.InverseTransformPoint(p));
            bool Active(Transform t) => t.parent == null || t.parent.gameObject.activeSelf;
            var moves = new List<object>();
            foreach (var m in dw.movePoints ?? new AIMovePoint[0])
            {
                if (m == null) { moves.Add(null); continue; }
                var look = new List<object>();
                if (m.LookAtPoints != null)
                    foreach (var l in m.LookAtPoints) look.Add(l != null ? Pos(l.position) : null);
                moves.Add(new SortedDictionary<string, object>
                {
                    ["position"] = Pos(m.transform.position), ["rotation"] = ser.Value(inv * m.transform.rotation),
                    ["radius"] = m.radius, ["waitTime"] = m.WaitTime, ["lookAtPoints"] = look, ["active"] = Active(m.transform),
                });
            }
            var cover = new List<object>();
            foreach (var c in dw.coverPoints ?? new AICoverPoint[0])
                cover.Add(c == null ? null : new SortedDictionary<string, object>
                {
                    ["position"] = Pos(c.transform.position), ["rotation"] = ser.Value(inv * c.transform.rotation),
                    ["coverDot"] = c.coverDot, ["active"] = Active(c.transform),
                });
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = id;
            rec["movePoints"] = moves;
            rec["coverPoints"] = cover;
            return rec;
        }

        private static object Zone(Ser ser, AIInformationZone z)
        {
            var tf = z.transform;
            var rec = Out.Obj();
            rec["$root"] = tf.root.name;
            rec["$path"] = VehicleDump.Path(tf, null);
            rec["position"] = ser.Value(tf.position);
            rec["rotation"] = ser.Value(tf.rotation);
            rec["bounds"] = ser.Value(z.bounds);
            var box = z.areaBox;
            rec["areaBox"] = new SortedDictionary<string, object>
            {
                ["position"] = ser.Value(box.position), ["rotation"] = ser.Value(box.rotation), ["extents"] = ser.Value(box.extents),
            };
            rec["virtual"] = z.Virtual;
            rec["shouldSleepAI"] = z.ShouldSleepAI;
            rec["useCalculatedCoverDistances"] = z.UseCalculatedCoverDistances;
            var cover = new List<object>();
            foreach (var c in z.coverPoints)
                cover.Add(c == null ? null : new SortedDictionary<string, object>
                {
                    ["position"] = ser.Value(c.transform.position), ["rotation"] = ser.Value(c.transform.rotation),
                    ["coverDot"] = c.coverDot, ["active"] = c.gameObject.activeInHierarchy,
                });
            rec["coverPoints"] = cover;
            var moves = new List<object>();
            foreach (var m in z.movePoints)
            {
                if (m == null) { moves.Add(null); continue; }
                var look = new List<object>();
                if (m.LookAtPoints != null)
                    foreach (var l in m.LookAtPoints) look.Add(l != null ? ser.Value(l.position) : null);
                moves.Add(new SortedDictionary<string, object>
                {
                    ["position"] = ser.Value(m.transform.position), ["rotation"] = ser.Value(m.transform.rotation),
                    ["radius"] = m.radius, ["waitTime"] = m.WaitTime, ["lookAtPoints"] = look,
                    ["active"] = m.gameObject.activeInHierarchy,
                });
            }
            rec["movePoints"] = moves;
            var paths = new List<object>();
            foreach (var p in z.paths)
            {
                if (p == null) continue;
                var idx = new List<object>();
                foreach (var pt in p.Points) idx.Add(z.movePoints.IndexOf(pt));
                paths.Add(new SortedDictionary<string, object> { ["loopMode"] = p.LoopMode.ToString(), ["points"] = idx });
            }
            rec["paths"] = paths;
            rec["grid"] = Grid(ser, z);
            return rec;
        }

        /// <summary>
        /// The zone's <c>AIInformationGrid</c> as Init built it (null: no grid, pickers scan the arrays):
        /// per cell (z-major) its HashSet items as indices into movePoints / coverPoints (-1: not in them).
        /// </summary>
        private static object Grid(Ser ser, AIInformationZone z)
        {
            var g = (AIInformationGrid)HarmonyLib.AccessTools.Field(typeof(AIInformationZone), "grid").GetValue(z);
            if (g == null) return null;
            var rec = Out.Obj();
            rec["cellSize"] = g.CellSize;
            rec["origin"] = ser.Value((Vector3)HarmonyLib.AccessTools.Field(typeof(AIInformationGrid), "origin").GetValue(g));
            rec["xCellCount"] = (int)HarmonyLib.AccessTools.Field(typeof(AIInformationGrid), "xCellCount").GetValue(g);
            rec["zCellCount"] = (int)HarmonyLib.AccessTools.Field(typeof(AIInformationGrid), "zCellCount").GetValue(g);
            var cells = new List<object>();
            foreach (var c in g.Cells ?? new AIInformationCell[0])
            {
                var moves = new List<object>();
                var covers = new List<object>();
                if (c != null)
                {
                    foreach (var m in c.MovePoints.Items) moves.Add(z.movePoints.IndexOf(m));
                    foreach (var p in c.CoverPoints.Items) covers.Add(z.coverPoints.IndexOf(p));
                }
                cells.Add(new SortedDictionary<string, object> { ["moves"] = moves, ["covers"] = covers });
            }
            rec["cells"] = cells;
            return rec;
        }
    }
}
