using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using Rust.Ai.Gen2.Nav;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// doornav.json (docs/server/AI.md § Tile builds): the nav-gate state <c>Door.InitializeNavGate</c>
    /// measures at ServerInit (animated leaves snapped closed/open, so not derivable from the prefab
    /// alone). Per Door prefab (a world door's, else one spawned at the origin and killed): IsNavGate,
    /// IsNpcOpenable, aperture raw/padded, leaf rest slabs (+ reverse start, region), swing roots, and
    /// every non-trigger collider with its door-local bounds and whether it is a moving (gate) collider.
    /// Per world door: pose, matrix and <c>RustNavDoorGates.GetBakeVolumes</c> at radius 0.25 / 0.5.
    /// Bounds are [center, extents].
    /// </summary>
    internal static class DoorNavDump
    {
        private const BindingFlags Inst = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;

        private static object F(Door d, string name) => typeof(Door).GetField(name, Inst)?.GetValue(d);

        public static void DoorNav(Out o)
        {
            var live = BaseNetworkable.serverEntities.OfType<Door>()
                .Where(d => d != null && d.net != null && !d.IsDestroyed)
                .OrderBy(d => d.net.ID.Value).ToList();
            var first = new Dictionary<uint, Door>();
            foreach (var d in live)
                if (!first.ContainsKey(d.prefabID)) first[d.prefabID] = d;
            var origin = new Vector3(0f, TerrainMeta.HeightMap != null ? TerrainMeta.HeightMap.GetHeight(Vector3.zero) : 0f, 0f);
            var prefabs = new List<object>();
            var failed = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null || go.GetComponent<Door>() == null) continue;
                try
                {
                    if (first.TryGetValue(e.Value, out var d))
                    {
                        prefabs.Add(Prefab(e.Key, d, "world"));
                        continue;
                    }
                    var spawned = GameManager.server.CreateEntity(e.Key, origin, Quaternion.identity) as Door;
                    if (spawned == null) { failed[e.Key] = "not a Door entity"; continue; }
                    spawned.Spawn();
                    prefabs.Add(Prefab(e.Key, spawned, "spawned"));
                    if (!spawned.IsDestroyed) spawned.Kill();
                }
                catch (Exception ex) { failed[e.Key] = ex.GetType().Name + ": " + ex.Message; }
            }
            var doors = new List<object>();
            foreach (var d in live)
            {
                try { doors.Add(World(d)); }
                catch (Exception ex) { failed[d.net.ID.Value.ToString()] = ex.GetType().Name + ": " + ex.Message; }
            }
            var tree = Out.Obj();
            tree["gatesEnabled"] = RustNavDoorGates.gatesEnabled;
            tree["leafSlabsEnabled"] = RustNavDoorGates.leafSlabsEnabled;
            tree["apertureHalfThickness"] = RustNavDoorGates.apertureHalfThickness;
            tree["apertureStepOver"] = RustNavDoorGates.apertureStepOver;
            tree["prefabs"] = prefabs;
            tree["doors"] = doors;
            tree["failed"] = failed;
            // `World` alone is this class's World(Door)
            uint size = global::World.Size, seed = global::World.Seed;
            o.Write($"doornav.{size}.{seed}.json", tree, prefabs.Count + doors.Count);
        }

        private static SortedDictionary<string, object> Prefab(string path, Door d, string source)
        {
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = d.prefabID;
            rec["source"] = source;
            rec["type"] = d.GetType().Name;
            rec["canNpcOpen"] = d.canNpcOpen;
            rec["isSecurityDoor"] = d.isSecurityDoor;
            rec["canReverseOpen"] = d.canReverseOpen;
            rec["isNpcOpenable"] = d.IsNpcOpenable;
            rec["isNavGate"] = d.IsNavGate;
            rec["hasNavSwingLeaf"] = d.HasNavSwingLeaf;
            rec["apertureRaw"] = B((Bounds)F(d, "navGateApertureRawLocal"));
            rec["aperture"] = B((Bounds)F(d, "navGateApertureLocal"));
            rec["leafRegion"] = B((Bounds)F(d, "navGateLeafRegionLocal"));
            rec["leafReverseSlabStart"] = F(d, "navGateLeafReverseSlabStart");
            var slabs = F(d, "navGateLeafRestSlabs") as List<Bounds>;
            rec["leafRestSlabs"] = slabs?.Select(b => (object)B(b)).ToList();
            var roots = F(d, "navGateSwingRoots") as List<Transform>;
            rec["swingRoots"] = roots?.Select(t => (object)PathOf(d.transform, t)).ToList();
            rec["colliders"] = Colliders(d);
            return rec;
        }

        /// <summary>Every non-trigger collider under the door, in GetComponentsInChildren order.</summary>
        private static List<object> Colliders(Door d)
        {
            var moving = F(d, "navGateMovingColliders") as HashSet<Collider>;
            var local = typeof(Door).GetMethod("TryGetColliderLocalBounds", Inst);
            var list = new List<object>();
            foreach (var c in d.GetComponentsInChildren<Collider>(true))
            {
                var r = Out.Obj();
                r["path"] = PathOf(d.transform, c.transform);
                r["siblings"] = Siblings(d.transform, c.transform);
                r["type"] = c.GetType().Name;
                r["trigger"] = c.isTrigger;
                r["enabled"] = c.enabled && c.gameObject.activeInHierarchy;
                r["layer"] = c.gameObject.layer;
                r["moving"] = moving != null && moving.Contains(c);
                var args = new object[] { c, null };
                var ok = local != null && (bool)local.Invoke(d, args);
                r["localBounds"] = ok ? B((Bounds)args[1]) : null;
                list.Add(r);
            }
            return list;
        }

        private static SortedDictionary<string, object> World(Door d)
        {
            var t = d.transform;
            var rec = Out.Obj();
            rec["id"] = d.net.ID.Value;
            rec["prefabID"] = d.prefabID;
            rec["position"] = V(t.position);
            rec["rotation"] = new[] { t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w };
            rec["localToWorld"] = M(t.localToWorldMatrix);
            rec["flags"] = (int)d.flags;
            rec["isNavGate"] = d.IsNavGate;
            rec["parent"] = d.GetParentEntity()?.net?.ID.Value;
            var slabs = F(d, "navGateLeafRestSlabs") as List<Bounds>;
            rec["leafSlabCount"] = slabs?.Count;
            rec["apertureRaw"] = B((Bounds)F(d, "navGateApertureRawLocal"));
            var bake = Out.Obj();
            foreach (var r in new[] { 0.25f, 0.5f })
                bake[r.ToString("0.00", System.Globalization.CultureInfo.InvariantCulture)] = Volumes(RustNavDoorGates.GetBakeVolumes(d, false, r));
            rec["bake"] = bake;
            return rec;
        }

        private static unsafe List<object> Volumes(RustNavDoorGates.BakeVolumes v)
        {
            var arr = typeof(RustNavDoorGates.BakeVolumes).GetField("volumes", Inst)?.GetValue(v) as NavMeshBuildVolume[];
            var leaves = (int)typeof(RustNavDoorGates.BakeVolumes).GetField("leafCount", Inst).GetValue(v);
            var list = new List<object>();
            for (var i = 0; i < v.Count; i++)
            {
                var x = arr[i];
                var verts = new float[x.nverts * 3];
                for (var k = 0; k < verts.Length; k++) verts[k] = x.verts[k];
                var r = Out.Obj();
                r["leaf"] = i < leaves;
                r["verts"] = verts;
                r["hmin"] = x.hmin;
                r["hmax"] = x.hmax;
                r["area"] = x.area;
                list.Add(r);
            }
            return list;
        }

        private static string PathOf(Transform root, Transform t)
        {
            var parts = new List<string>();
            for (var x = t; x != null && x != root; x = x.parent) parts.Add(x.name);
            parts.Reverse();
            return string.Join("/", parts);
        }

        private static List<int> Siblings(Transform root, Transform t)
        {
            var idx = new List<int>();
            for (var x = t; x != null && x != root; x = x.parent) idx.Add(x.GetSiblingIndex());
            idx.Reverse();
            return idx;
        }

        private static float[] V(Vector3 v) => new[] { v.x, v.y, v.z };

        // center/extents: Unity's storage; min/max would round
        private static float[][] B(Bounds b) => new[] { V(b.center), V(b.extents) };

        private static float[] M(Matrix4x4 m)
        {
            var r = new float[16];
            for (var i = 0; i < 16; i++) r[i] = m[i / 4, i % 4];
            return r;
        }
    }
}
