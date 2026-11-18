using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// bradley.json: BradleyAPC's declared fields (floats as hex, GameObjectRefs as paths) with the local
    /// pose chain of every Transform it references (turret, pitches, muzzles, eyes, COM), the entity
    /// bounds, the spawned body (EventDump.Body + ServerInit's mass frame), the server gib pieces and the
    /// main cannon shell's ServerProjectile/TimedExplosive fields, and the scientist deploy data (spawn
    /// groups, spawn points and the AIRoot zone's points, poses local to the hull) (docs/server/BRADLEY.md).
    /// </summary>
    internal static class BradleyDump
    {
        private const string Path = "assets/prefabs/npc/m2bradley/bradleyapc.prefab";

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        private static SortedDictionary<string, object> Local(Transform root, Transform t)
        {
            var r = Out.Obj();
            r["position"] = V(root.InverseTransformPoint(t.position));
            r["rotation"] = Q(Quaternion.Inverse(root.rotation) * t.rotation);
            r["active"] = t.gameObject.activeInHierarchy;
            return r;
        }

        private static object Scientists(BradleyAPC apc, Transform root)
        {
            var s = Out.Obj();
            var groups = new List<object>();
            foreach (var g in apc.ScientistSpawns)
            {
                var prefabs = new List<object>();
                foreach (var p in g.SpawnPrefabs) prefabs.Add(p?.resourcePath);
                var rec = Out.Obj();
                rec["bradleyHealth"] = H(g.BradleyHealth);
                rec["prefabs"] = prefabs;
                groups.Add(rec);
            }
            s["spawns"] = groups;
            var points = new List<object>();
            foreach (var p in apc.ScientistSpawnPoints) points.Add(p == null ? null : Local(root, p.transform));
            s["spawnPoints"] = points;
            var z = apc.AIRoot == null ? null : apc.AIRoot.GetComponent<AIInformationZone>();
            if (z != null)
            {
                var zone = Local(root, z.transform);
                zone["boundsCenter"] = V(z.bounds.center);
                zone["boundsExtents"] = V(z.bounds.extents);
                zone["virtual"] = z.Virtual;
                zone["setMovePointTerrainYOnEnable"] = z.SetMovePointTerrainYOnEnable;
                zone["useCalculatedCoverDistances"] = z.UseCalculatedCoverDistances;
                var cover = new List<object>();
                foreach (var c in z.GetComponentsInChildren<AICoverPoint>())
                {
                    var rec = Local(root, c.transform);
                    rec["coverDot"] = H(c.coverDot);
                    cover.Add(rec);
                }
                zone["coverPoints"] = cover;
                var moves = new List<object>();
                foreach (var m in z.GetComponentsInChildren<AIMovePoint>(true))
                {
                    var rec = Local(root, m.transform);
                    rec["radius"] = H(m.radius);
                    rec["waitTime"] = H(m.WaitTime);
                    rec["localPosition"] = V(m.transform.localPosition);
                    rec["lookAtPoints"] = m.LookAtPoints == null ? 0 : m.LookAtPoints.Count;
                    moves.Add(rec);
                }
                zone["movePoints"] = moves;
                zone["paths"] = z.GetComponentsInChildren<AIMovePointPath>().Length;
                s["zone"] = zone;
            }
            return s;
        }

        public static void Bradley(Out o)
        {
            var go = Game.Prefab(Path);
            var apc = go == null ? null : go.GetComponent<BradleyAPC>();
            var root = Out.Obj();
            if (apc != null)
            {
                var transforms = Out.Obj();
                root["bradley"] = HeliDump.Fields(apc, go.transform, transforms);
                root["transforms"] = transforms;
                var b = Out.Obj();
                b["center"] = V(apc.bounds.center);
                b["extents"] = V(apc.bounds.extents);
                root["bounds"] = b;
                root["body"] = Ch47Dump.Live(Path, EventDump.Body(go));
                root["gibs"] = HeliDump.Gibs(apc.servergibs);
                root["scientists"] = Scientists(apc, go.transform);
                var shell = apc.mainCannonProjectile?.Get();
                if (shell != null)
                {
                    var none = Out.Obj();
                    root["shellProjectile"] = HeliDump.Fields(shell.GetComponent<ServerProjectile>(), shell.transform, none);
                    root["shellExplosive"] = HeliDump.Fields(shell.GetComponent<TimedExplosive>(), shell.transform, none);
                }
            }
            root["launchSite"] = LaunchSite();
            o.Write("bradley.json", root, apc == null ? 0 : 1);
        }

        /// The world's `BradleySpawner` (launch site): its fields and `path` in world space (nodes with
        /// `linked` as node indices, interest zones, speed zones' OBB inputs); null on worlds without one.
        private static object LaunchSite()
        {
            var sp = BradleySpawner.singleton;
            if (sp == null || sp.path == null)
            {
                return null;
            }
            var r = Out.Obj();
            r["prefab"] = sp.bradleyPrefab?.resourcePath;
            r["initialSpawn"] = sp.initialSpawn;
            r["minRespawnTimeMinutes"] = H(sp.minRespawnTimeMinutes);
            r["maxRespawnTimeMinutes"] = H(sp.maxRespawnTimeMinutes);
            var bp = sp.path;
            var nodes = new List<object>();
            foreach (var n in bp.nodes)
            {
                var nr = Out.Obj();
                nr["position"] = V(n.Position);
                nr["straightaway"] = n.straightaway;
                nr["maxVelocityOnApproach"] = H(n.maxVelocityOnApproach);
                var links = new List<object>();
                foreach (var l in n.linked)
                {
                    links.Add(bp.nodes.IndexOf(l));
                }
                nr["linked"] = links;
                nodes.Add(nr);
            }
            r["nodes"] = nodes;
            var interest = new List<object>();
            foreach (var z in bp.interestZones)
            {
                interest.Add(V(z.Position));
            }
            r["interest"] = interest;
            var speed = new List<object>();
            foreach (var z in bp.speedZones)
            {
                var zr = Out.Obj();
                zr["position"] = V(z.transform.position);
                zr["lossyScale"] = V(z.transform.lossyScale);
                zr["rotation"] = Q(z.transform.rotation);
                zr["boundsCenter"] = V(z.bounds.center);
                zr["boundsExtents"] = V(z.bounds.extents);
                zr["maxVelocityPerSec"] = H(z.maxVelocityPerSec);
                speed.Add(zr);
            }
            r["speedZones"] = speed;
            return r;
        }
    }
}
