using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// vehiclespawners.json: each VehicleSpawner / VehicleVendor prefab's colliders (Vis.Entities
    /// finds them by these), the spawner's <c>spawnOffset</c> and <c>additionalNudgeTrigger</c> poses
    /// local to the root (floats as hex), and the live links ServerInit made on this map: vendor →
    /// spawner (<c>FindVehicleSpawner</c>), spawner → repairable pad.
    /// </summary>
    internal static class VehicleSpawnerDump
    {
        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        private static SortedDictionary<string, object> Local(Transform root, Transform t)
        {
            var r = Out.Obj();
            r["position"] = V(root.InverseTransformPoint(t.position));
            r["rotation"] = Q(Quaternion.Inverse(root.rotation) * t.rotation);
            r["lossyScale"] = V(t.lossyScale);
            return r;
        }

        private static object Collider(Transform root, Collider c)
        {
            var r = Local(root, c.transform);
            r["name"] = c.gameObject.name;
            r["type"] = c.GetType().Name;
            r["layer"] = c.gameObject.layer;
            r["isTrigger"] = c.isTrigger;
            r["enabled"] = c.enabled && c.gameObject.activeInHierarchy;
            switch (c)
            {
                case BoxCollider b: r["center"] = V(b.center); r["size"] = V(b.size); break;
                case SphereCollider s: r["center"] = V(s.center); r["radius"] = H(s.radius); break;
                case CapsuleCollider k: r["center"] = V(k.center); r["radius"] = H(k.radius); r["height"] = H(k.height); r["direction"] = k.direction; break;
            }
            return r;
        }

        private static List<object> Colliders(GameObject go) =>
            go.GetComponentsInChildren<Collider>(true).Select(c => Collider(go.transform, c)).ToList();

        public static void Spawners(Out o)
        {
            var prefabs = new List<object>();
            foreach (var path in GameManifest.Current.entities.OrderBy(p => p, StringComparer.Ordinal))
            {
                var go = GameManager.server.FindPrefab(path);
                if (go == null) continue;
                var spawner = go.GetComponent<VehicleSpawner>();
                var rec = Out.Obj();
                rec["prefab"] = path.ToLowerInvariant();
                if (go.GetComponent<VehicleSpawner.IVehicleSpawnUser>() != null)
                {
                    // only which layers a spawn user occupies (GetVehicleOccupying / CleanupArea's 32768)
                    rec["spawnUserLayers"] = go.GetComponentsInChildren<Collider>(true).Where(c => !c.isTrigger).Select(c => c.gameObject.layer).Distinct().OrderBy(l => l).ToList();
                    prefabs.Add(rec);
                    continue;
                }
                if (spawner == null && go.GetComponent<VehicleVendor>() == null) continue;
                rec["colliders"] = Colliders(go);
                if (spawner != null)
                {
                    rec["spawnOffset"] = spawner.spawnOffset == null ? null : Local(go.transform, spawner.spawnOffset);
                    rec["type"] = spawner.GetType().Name;
                    rec["spawnerType"] = spawner.spawnerType.ToString();
                    rec["spawnNudgeRadius"] = H(spawner.spawnNudgeRadius);
                    rec["cleanupRadius"] = H(spawner.cleanupRadius);
                    rec["occupyRadius"] = H(spawner.occupyRadius);
                    rec["safeRadius"] = H(spawner.safeRadius);
                    rec["occupyLayer"] = spawner.GetOccupyLayer();
                    rec["objectsToSpawn"] = (spawner.objectsToSpawn ?? new VehicleSpawner.SpawnPair[0]).Select(p => (object)new SortedDictionary<string, object>
                    {
                        ["message"] = p.message,
                        ["prefab"] = p.prefabToSpawn?.resourcePath,
                    }).ToList();
                    var nudge = spawner.additionalNudgeTrigger;
                    rec["nudgeTrigger"] = nudge == null ? null : nudge.GetComponents<Collider>().Select(c => Collider(go.transform, c)).ToList();
                }
                prefabs.Add(rec);
            }
            var live = new List<object>();
            foreach (var e in BaseNetworkable.serverEntities.OfType<BaseEntity>().OrderBy(e => e.net.ID.Value))
            {
                if (!(e is VehicleVendor) && !(e is VehicleSpawner)) continue;
                var rec = Out.Obj();
                rec["id"] = e.net.ID.Value;
                rec["prefab"] = e.PrefabName;
                rec["position"] = V(e.transform.position);
                rec["rotation"] = Q(e.transform.rotation);
                if (e is VehicleVendor v)
                {
                    var s = v.GetVehicleSpawner();
                    rec["spawner"] = s != null ? (object)s.net.ID.Value : null;
                    rec["reserved1"] = v.HasFlag(BaseEntity.Flags.Reserved1);
                }
                if (e is VehicleSpawner sp)
                {
                    var pad = Traverse.Create(sp).Field("repairableVehiclePadRef").GetValue<EntityRef<RepairableVehiclePad>>().Get(true);
                    rec["pad"] = pad != null ? (object)pad.net.ID.Value : null;
                    rec["spawnOffsetWorld"] = sp.spawnOffset == null ? null : V(sp.spawnOffset.position);
                }
                live.Add(rec);
            }
            var root = Out.Obj();
            root["prefabs"] = prefabs;
            root["live"] = live;
            o.Write("vehiclespawners.json", root, live.Count);
        }
    }
}
