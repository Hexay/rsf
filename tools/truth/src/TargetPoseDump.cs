using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// targetposes.json (docs/physics/PHYSICS.md § Target poses): each ReactiveTarget prefab spawned at
    /// the origin with <c>movableColliderRoot</c> upright (<c>SetCollidersUpright</c>) and knocked
    /// down (<c>SetCollidersKnockedDown</c>, OnFlagsChanged without On). Per non-trigger collider:
    /// DoorPoseDump's record (bake key, layer, shape) with states <c>upright</c> / <c>knocked</c>.
    /// </summary>
    internal static class TargetPoseDump
    {
        public static void TargetPoses(Out o)
        {
            var origin = new Vector3(0f, TerrainMeta.HeightMap != null ? TerrainMeta.HeightMap.GetHeight(Vector3.zero) : 0f, 0f);
            var prefabs = new List<object>();
            var failed = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null || go.GetComponent<ReactiveTarget>() == null) continue;
                ReactiveTarget t = null;
                try
                {
                    t = GameManager.server.CreateEntity(e.Key, origin, Quaternion.identity) as ReactiveTarget;
                    if (t == null) { failed[e.Key] = "not a ReactiveTarget entity"; continue; }
                    t.Spawn();
                    prefabs.Add(Prefab(e.Key, t));
                }
                catch (Exception ex) { failed[e.Key] = ex.GetType().Name + ": " + ex.Message; }
                finally { if (t != null && !t.IsDestroyed) t.Kill(); }
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["failed"] = failed;
            o.Write("targetposes.json", tree, prefabs.Count);
        }

        private static SortedDictionary<string, object> Prefab(string path, ReactiveTarget t)
        {
            var colliders = t.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).ToList();
            var recs = colliders.Select(c => DoorPoseDump.Collider(t.transform, c)).ToList();
            foreach (var (name, knocked) in new[] { ("upright", false), ("knocked", true) })
            {
                if (knocked) t.SetCollidersKnockedDown();
                else t.SetCollidersUpright();
                for (var i = 0; i < colliders.Count; i++)
                {
                    var s = Out.Obj();
                    s["enabled"] = colliders[i].enabled && colliders[i].gameObject.activeInHierarchy;
                    s["chain"] = DoorPoseDump.Chain(t.transform, colliders[i].transform);
                    ((SortedDictionary<string, object>)recs[i]["states"])[name] = s;
                }
            }
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = t.prefabID;
            rec["type"] = t.GetType().Name;
            rec["movableRoot"] = t.movableColliderRoot != null ? DoorPoseDump.PathOf(t.transform, t.movableColliderRoot) : null;
            rec["colliders"] = recs.Cast<object>().ToList();
            return rec;
        }
    }
}
