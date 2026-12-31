using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// What ZiplineLaunchPoint.FindZiplineTarget finds. ziplineprefabs.json: <c>prefabs</c>, per entity or map prefab
    /// path (lowercase) its ZiplineTargets, <c>chain</c> as TrainDump; <c>failed</c>, map prefabs that don't load. ziplines.SIZE.SEED.json, only to check ours against: <c>targets</c> the
    /// map carries (world pose) and <c>launch</c>, the live launch points with what PostMapEntitySpawn left them. Floats as bits.
    /// </summary>
    internal static class ZiplineDump
    {
        /// <summary>Needs MonumentTriggerDump.Arm: map prefabs' bundles are unloaded once the world stands.</summary>
        public static bool Selected => Out.Only == null || Out.Only.Contains("ziplineprefabs");

        public static void Prefabs(Out o)
        {
            var root = Out.Obj();
            var failed = new List<object>();
            int n = 0;
            var map = MonumentTriggerDump.WorldPrefabs();
            foreach (var p in GameManifest.Current.prefabProperties)
                if (p.name.Contains("/autospawn/decor/powerline/")) map.Add(p.name);
            foreach (var path in Game.Entities().Select(kv => kv.Key).Concat(map))
            {
                var go = Game.Prefab(path);
                if (go == null)
                {
                    if (map.Contains(path)) failed.Add(path);
                    continue;
                }
                var list = go.GetComponentsInChildren<ZiplineTarget>(true).Select(t => Target(t, go.transform)).ToList<object>();
                if (map.Contains(path)) MonumentTriggerDump.Drop(path);
                if (list.Count == 0) continue;
                root[path.ToLowerInvariant()] = list;
                n += list.Count;
            }
            var file = Out.Obj();
            file["prefabs"] = root;
            file["failed"] = failed;
            o.Write("ziplineprefabs.json", file, n);
        }

        public static void Scene(Out o)
        {
            var targets = UnityEngine.Object.FindObjectsOfType<ZiplineTarget>(true).Select(t => Target(t, null)).ToList();
            var launch = new List<object>();
            foreach (var p in BaseNetworkable.serverEntities.OfType<ZiplineLaunchPoint>())
            {
                var rec = Out.Obj();
                rec["position"] = TrainDump.V(p.transform.position);
                rec["rotation"] = Q(p.transform.rotation);
                rec["targets"] = Vs(p, "ziplineTargets");
                rec["line"] = Vs(p, "linePoints");
                launch.Add(rec);
            }
            var root = Out.Obj();
            root["targets"] = targets;
            root["launch"] = launch;
            o.Write($"ziplines.{World.Size}.{World.Seed}.json", root, targets.Count);
        }

        /// <summary>A target; its colliders matter because OverlapSphere finds it by the first one hit.</summary>
        private static SortedDictionary<string, object> Target(ZiplineTarget t, Transform root)
        {
            var rec = Out.Obj();
            rec["path"] = root == null ? Hierarchy(t.transform) : VehicleDump.Path(t.transform, root);
            rec["active"] = root == null ? t.gameObject.activeInHierarchy : ActiveBelow(t.transform, root);
            rec["chain"] = TrainDump.Chain(t.transform);
            rec["position"] = TrainDump.V(t.transform.position);
            rec["rotation"] = Q(t.transform.rotation);
            rec["forward"] = TrainDump.V(t.transform.forward);
            rec["targetIsSelf"] = t.Target == t.transform;
            rec["targetPosition"] = t.Target == null ? null : TrainDump.V(t.Target.position);
            rec["targetForward"] = t.Target == null ? null : TrainDump.V(t.Target.forward);
            rec["isChainPoint"] = t.IsChainPoint;
            rec["dotMin"] = TrainDump.Bits(t.MonumentConnectionDotMin);
            rec["dotMax"] = TrainDump.Bits(t.MonumentConnectionDotMax);
            rec["colliders"] = t.GetComponents<Collider>().Select(c => Collider(c)).ToList<object>();
            return rec;
        }

        internal static SortedDictionary<string, object> Collider(Collider c)
        {
            var rec = Out.Obj();
            rec["type"] = c.GetType().Name;
            rec["layer"] = c.gameObject.layer;
            rec["enabled"] = c.enabled;
            rec["trigger"] = c.isTrigger;
            if (c is BoxCollider b)
            {
                rec["center"] = TrainDump.V(b.center);
                rec["size"] = TrainDump.V(b.size);
            }
            else if (c is SphereCollider s)
            {
                rec["center"] = TrainDump.V(s.center);
                rec["radius"] = TrainDump.Bits(s.radius);
            }
            return rec;
        }

        private static List<object> Vs(ZiplineLaunchPoint p, string field)
        {
            var f = typeof(ZiplineLaunchPoint).GetField(field, BindingFlags.Instance | BindingFlags.NonPublic)
                ?? throw new MissingFieldException(nameof(ZiplineLaunchPoint), field);
            return ((List<Vector3>)f.GetValue(p))?.Select(v => (object)TrainDump.V(v)).ToList();
        }

        internal static List<object> Q(Quaternion q) =>
            new List<object> { TrainDump.Bits(q.x), TrainDump.Bits(q.y), TrainDump.Bits(q.z), TrainDump.Bits(q.w) };

        /// <summary>Every node below the root is on (an instance's root is active).</summary>
        internal static bool ActiveBelow(Transform t, Transform root)
        {
            for (; t != root; t = t.parent) if (!t.gameObject.activeSelf) return false;
            return true;
        }

        private static string Hierarchy(Transform t) => t.parent == null ? "/" + t.name : Hierarchy(t.parent) + "/" + t.name;
    }
}
