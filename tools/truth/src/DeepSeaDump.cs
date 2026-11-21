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
    /// order), each group in prefab space with its `$points` (spawngroups.json's group records);
    /// `islandNavMeshes`: per island its MonumentNavMesh's `GetBounds().size` and node position.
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

        // every ExcavatorSignalComputer prefab's fields and its dropPoints in prefab space
        private static SortedDictionary<string, object> SignalComputers(Ser ser)
        {
            var all = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var c = Game.Prefab(e.Key)?.GetComponent<ExcavatorSignalComputer>();
                if (c == null) continue;
                var r = Out.Obj();
                r["requiresPowerToCharge"] = c.requiresPowerToCharge;
                r["startChargeMin"] = c.startChargeMin;
                r["startChargeMax"] = c.startChargeMax;
                r["maxNumSuppliesCalled"] = c.maxNumSuppliesCalled;
                r["supplyPlanePrefab"] = c.supplyPlanePrefab?.resourcePath;
                r["dropPoints"] = (c.dropPoints ?? new Transform[0]).Select(t => (object)ser.Value(c.transform.InverseTransformPoint(t.position))).ToList();
                all[e.Key] = r;
            }
            return all;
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
                // UpdateNavMeshAndWait sizes the island's IndependantNavmesh by GetBounds().size
                var navs = Out.Obj();
                foreach (var r in m.islandRefs ?? new GameObjectRef[0])
                {
                    var island = Game.Prefab(r.resourcePath)?.GetComponent<DeepSeaIsland>();
                    var mn = island?.monumentNavMesh;
                    if (mn == null) continue;
                    var n = Out.Obj();
                    n["size"] = ser.Value(mn.GetBounds().size);
                    n["$position"] = ser.Value(island.transform.InverseTransformPoint(mn.transform.position));
                    navs[r.resourcePath] = n;
                }
                root["islandNavMeshes"] = navs;
                root["excavatorSignalComputers"] = SignalComputers(ser);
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
                // Ser keeps a Phrase's English only; the toast also sends its token
                root["wipeStepTokens"] = steps.Cast<object>().Select(s =>
                {
                    var phrase = s.GetType().GetField("message")?.GetValue(s);
                    return phrase?.GetType().GetField("token")?.GetValue(phrase);
                }).ToList();
                var portal = Game.Prefab(m.PortalPrefab?.resourcePath)?.GetComponent<BaseEntity>();
                if (portal != null) root["portalBounds"] = ser.Value(portal.bounds);
            }
            o.Write("deepsea.json", root, m == null ? 0 : 1);
        }
    }
}
