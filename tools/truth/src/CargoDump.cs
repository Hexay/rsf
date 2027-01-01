using System;
using System.Collections;
using System.Collections.Generic;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// cargo.&lt;size&gt;.&lt;seed&gt;.json: the cargo ship event's data (docs/server/EVENTS.md § Cargo ship). `ship`:
    /// CargoShip's serialized fields (HeliDump.Fields), the pose chains of the transforms they name
    /// (`transforms`) and of each `crateSpawns` entry (`crateSpawns`, in list order), `layouts`,
    /// the layouts' scientist `spawnGroups` and their `astarGraphs` (NpcSpawnerDump), its
    /// `triggerParents` (ParentDump's records); all of these also alone as cargoship.json, for any map.
    /// World-dependent (hence the per-world name): `oceanPatrolFar` (generated at boot),
    /// `harbors` (CargoShip.harbors after CalculateHarborApproachNodes: approach node, path nodes'
    /// positions and maxVelocityOnApproach, the harbor transform), `ferryAvoid` (every collider
    /// tagged FerryAvoid: shape, world pose). Floats as hex bits.
    /// </summary>
    internal static class CargoDump
    {
        private const string Path = "assets/content/vehicles/boats/cargoship/cargoshiptest.prefab";

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        public static void Cargo(Out o)
        {
            var root = Out.Obj();
            var go = Game.Prefab(Path);
            var ship = go == null ? null : go.GetComponent<CargoShip>();
            if (ship != null)
            {
                var transforms = Out.Obj();
                root["ship"] = HeliDump.Fields(ship, go.transform, transforms);
                root["transforms"] = transforms;
                var crates = new List<object>();
                foreach (var t in ship.crateSpawns) crates.Add(HeliDump.ChainOf(t, go.transform));
                root["crateSpawns"] = crates;
                root["layouts"] = ship.layouts?.Length ?? 0;
                var graphs = new List<BasePath>();
                root["spawnGroups"] = SpawnGroups(ship, go.transform, graphs);
                root["astarGraphs"] = NpcSpawnerDump.Graphs(graphs, go.transform);
                // the ship isn't in components.json: its parenting triggers (scientists, players)
                var parents = new List<object>();
                ParentDump.Add(new Ser(maxDepth: 4, maxList: 128), go, parents);
                root["triggerParents"] = parents;
                o.Write("cargoship.json", root, 1);
            }
            // internal field
            var path = TerrainMeta.Path == null ? null
                : (List<Vector3>)AccessTools.Field(typeof(TerrainPath), "OceanPatrolFar").GetValue(TerrainMeta.Path);
            var patrol = new List<object>();
            if (path != null) foreach (var p in path) patrol.Add(V(p));
            root["oceanPatrolFar"] = patrol;
            root["harbors"] = Harbors();
            root["ferryAvoid"] = FerryAvoid();
            o.Write($"cargo.{World.Size}.{World.Seed}.json", root, ship == null ? 0 : 1);
        }

        /// Each layout's SpawnGroups (NPCSpawners: the ship's scientists): fields, `$layout`, pose chain
        /// under the ship, and every spawn point with its own `activeSelf` (layouts are inactive in the prefab).
        private static List<object> SpawnGroups(CargoShip ship, Transform root, List<BasePath> graphs)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var list = new List<object>();
            for (int i = 0; i < (ship.layouts?.Length ?? 0); i++)
            {
                if (ship.layouts[i] == null) continue;
                foreach (var sg in ship.layouts[i].GetComponentsInChildren<SpawnGroup>(true))
                {
                    var rec = ser.Expand(sg);
                    rec["$type"] = sg.GetType().Name;
                    rec["$layout"] = i;
                    rec["$activeSelf"] = sg.gameObject.activeSelf;
                    rec["$chain"] = HeliDump.ChainOf(sg.transform, root);
                    var points = new List<object>();
                    foreach (var p in sg.GetComponentsInChildren<BaseSpawnPoint>(true))
                    {
                        var pr = ser.Expand(p);
                        pr["$type"] = p.GetType().Name;
                        pr["$activeSelf"] = p.gameObject.activeSelf;
                        pr["$chain"] = HeliDump.ChainOf(p.transform, root);
                        points.Add(pr);
                    }
                    rec["$points"] = points;
                    if (sg is NPCSpawner s) NpcSpawnerDump.Add(rec, s, ship.layouts[i].transform, root, graphs);
                    list.Add(rec);
                }
            }
            return list;
        }

        private static List<object> Harbors()
        {
            var r = new List<object>();
            AccessTools.Method(typeof(CargoShip), "CalculateHarborApproachNodes").Invoke(null, null);
            var list = (IList)AccessTools.Field(typeof(CargoShip), "harbors").GetValue(null);
            foreach (var h in list)
            {
                var t = h.GetType();
                var bp = (BasePath)AccessTools.Field(t, "harborPath").GetValue(h);
                var tf = (Transform)AccessTools.Field(t, "harborTransform").GetValue(h);
                var rec = Out.Obj();
                rec["approachNode"] = (int)AccessTools.Field(t, "approachNode").GetValue(h);
                rec["transform"] = tf == null ? null : tf.name;
                rec["transformPosition"] = tf == null ? null : V(tf.position);
                var nodes = new List<object>();
                if (bp != null)
                {
                    foreach (var n in bp.nodes)
                    {
                        var nr = Out.Obj();
                        nr["position"] = V(n.Position);
                        nr["maxVelocityOnApproach"] = H(n.maxVelocityOnApproach);
                        nodes.Add(nr);
                    }
                }
                rec["nodes"] = nodes;
                rec["hasProximityManager"] = bp != null && bp.GetComponent<HarborProximityManager>() != null;
                r.Add(rec);
            }
            return r;
        }

        private static List<object> FerryAvoid()
        {
            var r = new List<object>();
            foreach (var go in GameObject.FindGameObjectsWithTag("FerryAvoid"))
            {
                foreach (var c in go.GetComponents<Collider>())
                {
                    var tf = c.transform;
                    var rec = Out.Obj();
                    rec["root"] = tf.root.name;
                    rec["name"] = tf.name;
                    rec["type"] = c.GetType().Name;
                    rec["isTrigger"] = c.isTrigger;
                    rec["enabled"] = c.enabled && go.activeInHierarchy;
                    rec["layer"] = go.layer;
                    rec["position"] = V(tf.position);
                    rec["rotation"] = Q(tf.rotation);
                    rec["lossyScale"] = V(tf.lossyScale);
                    rec["boundsCenter"] = V(c.bounds.center);
                    rec["boundsSize"] = V(c.bounds.size);
                    switch (c)
                    {
                        case BoxCollider b: rec["center"] = V(b.center); rec["size"] = V(b.size); break;
                        case SphereCollider s: rec["center"] = V(s.center); rec["radius"] = H(s.radius); break;
                        case CapsuleCollider k: rec["center"] = V(k.center); rec["radius"] = H(k.radius); rec["height"] = H(k.height); rec["direction"] = k.direction; break;
                    }
                    r.Add(rec);
                }
            }
            return r;
        }
    }
}
