using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// deepsea.json: the deep sea manager prefab's content refs, in array order (the opening shuffles
    /// them by one Random.value each: docs/server/EVENTS.md § Deep sea) — `floatingCityRefs`,
    /// `islandRefs`, `ghostShipRefs` as resource paths, and `PortalPrefab`; `spawners`: per island
    /// and ghost ship ref its `_spawnGroups` as `GetAllSpawnGroups` finds them (active, hierarchy
    /// order), each group in prefab space with its `$points` (spawngroups.json's group records).
    /// </summary>
    internal static class DeepSeaDump
    {
        private const string Path = "assets/bundled/prefabs/system/deep_sea_manager.prefab";

        private static List<object> Paths(GameObjectRef[] refs) =>
            (refs ?? new GameObjectRef[0]).Select(r => (object)r.resourcePath).ToList();

        private static List<object> Groups(Ser ser, GameObject go)
        {
            var groups = new List<object>();
            foreach (var sg in go.GetComponentsInChildren<SpawnGroup>())
            {
                var rec = SpawnGroupDump.Local(ser, sg, sg.transform, go.transform);
                rec["$points"] = sg.GetComponentsInChildren<BaseSpawnPoint>().Select(p => (object)SpawnGroupDump.Local(ser, p, p.transform, go.transform)).ToList();
                groups.Add(rec);
            }
            return groups;
        }

        public static void DeepSea(Out o)
        {
            var m = Game.Prefab(Path)?.GetComponent<DeepSeaManager>();
            var root = Out.Obj();
            if (m != null)
            {
                root["floatingCityRefs"] = Paths(m.floatingCityRefs);
                root["islandRefs"] = Paths(m.islandRefs);
                root["ghostShipRefs"] = Paths(m.ghostShipRefs);
                root["PortalPrefab"] = m.PortalPrefab?.resourcePath;
                var ser = new Ser(maxDepth: 2, maxList: 64);
                var spawners = Out.Obj();
                foreach (var r in (m.islandRefs ?? new GameObjectRef[0]).Concat(m.ghostShipRefs ?? new GameObjectRef[0]))
                {
                    var go = Game.Prefab(r.resourcePath);
                    if (go != null) spawners[r.resourcePath] = Groups(ser, go);
                }
                root["spawners"] = spawners;
                var crates = Out.Obj();
                foreach (var r in m.ghostShipRefs ?? new GameObjectRef[0])
                {
                    var ship = Game.Prefab(r.resourcePath)?.GetComponent<Prefabs.Misc.GhostShip>();
                    if (ship == null) continue;
                    crates[r.resourcePath] = (ship.crateSpawnPoints ?? new Transform[0])
                        .Select(t =>
                        {
                            var p = Out.Obj();
                            p["$position"] = ser.Value(ship.transform.InverseTransformPoint(t.position));
                            p["$rotation"] = ser.Value(Quaternion.Inverse(ship.transform.rotation) * t.rotation);
                            return (object)p;
                        }).ToList();
                }
                root["crateSpawnPoints"] = crates;
                var crateRefs = Out.Obj();
                foreach (var r in m.ghostShipRefs ?? new GameObjectRef[0])
                    crateRefs[r.resourcePath] = Game.Prefab(r.resourcePath)?.GetComponent<Prefabs.Misc.GhostShip>()?.hackableLockedCratePrefab?.resourcePath;
                root["hackableLockedCratePrefabs"] = crateRefs;
                root["DeepSeaBillboardPrefab"] = m.DeepSeaBillboardPrefab?.resourcePath;
                root["MainIslandBillboardPrefab"] = m.MainIslandBillboardPrefab?.resourcePath;
                root["EndWipeRadiationCurve"] = (m.EndWipeRadiationCurve?.keys ?? new Keyframe[0])
                    .Select(k => (object)new List<object> { k.time, k.value, k.inTangent, k.outTangent }).ToList();
                var steps = (System.Array)HarmonyLib.AccessTools.Field(typeof(DeepSeaManager), "wipeSteps").GetValue(m) ?? new object[0];
                root["wipeSteps"] = steps.Cast<object>().Select(s => ser.Value(s)).ToList();
                var portal = Game.Prefab(m.PortalPrefab?.resourcePath)?.GetComponent<BaseEntity>();
                if (portal != null) root["portalBounds"] = ser.Value(portal.bounds);
            }
            o.Write("deepsea.json", root, m == null ? 0 : 1);
        }
    }
}
