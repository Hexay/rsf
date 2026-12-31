using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// mapscene.json: the scene components each map prefab carries that are no entities, before it is placed. Per prefab
    /// path (lowercase), in GetComponentsInChildren order: spawn <c>groups</c> (with their <c>$points</c>),
    /// <c>individuals</c>, <c>puzzles</c>, <c>resetObjects</c>, <c>boats</c>, <c>wakes</c>, <c>radiation</c>,
    /// <c>safezones</c>, <c>monuments</c>, <c>spawnpoints</c> (those in the registry), <c>powerlines</c>. A record has
    /// Ser's fields, `MapPrefabDump.Placed`'s chain and its place among the prefab's scripts (<c>order</c>: Awake's); <c>$path</c> is below the prefab's root. One under an entity has
    /// that entity's index in mapprefabs.json (<c>entity</c>, the topmost) and <c>entityPath</c>, its path below it:
    /// the entity leaves the scene. <c>dwellings</c>, <c>npcs</c>: spawngroups.json's `prefabs` and `npcs` for every
    /// group of any map prefab. Dump on a generated world, as mapprefabs.json.
    /// </summary>
    internal static class MapSceneDump
    {
        public static bool Selected => Out.Only == null || Out.Only.Contains("mapscene");

        public static void Scene(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            var root = Out.Obj();
            var failed = new List<object>();
            var spawned = new SortedSet<string>(System.StringComparer.Ordinal);
            int n = 0;
            foreach (var path in MapPrefabDump.Paths())
            {
                var go = Game.Prefab(path);
                if (go == null)
                {
                    failed.Add(path);
                    continue;
                }
                var rec = Carried(ser, go);
                if (rec.Count > 0) root[path.ToLowerInvariant()] = rec;
                n += rec.Count;
                foreach (var e in go.GetComponentsInChildren<SpawnGroup>(true).Where(g => g.prefabs != null).SelectMany(g => g.prefabs))
                    if (!string.IsNullOrEmpty(e?.prefab?.resourcePath)) spawned.Add(e.prefab.resourcePath);
                MonumentTriggerDump.Drop(path);
            }
            var file = Out.Obj();
            var seen = new HashSet<string>();
            file["dwellings"] = SpawnGroupDump.Dwellings(ser, seen, spawned);
            file["npcs"] = SpawnGroupDump.Npcs(seen);
            file["prefabs"] = root;
            file["failed"] = failed;
            o.Write("mapscene.json", file, n);
        }

        private static SortedDictionary<string, object> Carried(Ser ser, GameObject go)
        {
            var root = go.transform;
            var entities = go.GetComponentsInChildren<BaseEntity>(true);
            var order = new Dictionary<Component, int>();
            foreach (var m in go.GetComponentsInChildren<MonoBehaviour>(true)) if (m != null) order[m] = order.Count;
            var rec = Out.Obj();

            SortedDictionary<string, object> One(Component c, bool colliders)
            {
                var d = MapPrefabDump.Placed(c.transform, root);
                d["order"] = order[c];
                foreach (var kv in ser.Expand(c)) d[kv.Key] = kv.Value;
                d["$type"] = c.GetType().Name;
                d["$path"] = VehicleDump.Path(c.transform, root);
                d["$enabled"] = !(c is Behaviour b) || b.enabled;
                var top = c.GetComponentsInParent<BaseEntity>(true).LastOrDefault();
                if (top != null)
                {
                    d["entity"] = System.Array.IndexOf(entities, top);
                    d["entityName"] = top.name;
                    d["entityPath"] = VehicleDump.Path(c.transform, top.transform);
                }
                if (colliders) d["colliders"] = c.GetComponents<Collider>().Select(ZiplineDump.Collider).ToList<object>();
                return d;
            }

            void All<T>(string key, bool colliders, System.Action<T, SortedDictionary<string, object>> more = null) where T : Component
            {
                var list = new List<object>();
                foreach (var c in go.GetComponentsInChildren<T>(true))
                {
                    var d = One(c, colliders);
                    more?.Invoke(c, d);
                    list.Add(d);
                }
                if (list.Count > 0) rec[key] = list;
            }

            All<SpawnGroup>("groups", true, (g, d) => d["$points"] = g.GetComponentsInChildren<BaseSpawnPoint>(true).Select(p => One(p, false)).ToList<object>());
            All<IndividualSpawner>("individuals", false);
            All<PuzzleReset>("puzzles", false, (r, d) =>
            {
                var ent = r.GetComponent<BaseEntity>();
                d["$entity"] = ent == null ? null : ent.GetType().Name;
                d["originChain"] = r.playerDetectionOrigin == null ? null : TrainDump.Chain(r.playerDetectionOrigin);
            });
            All<PuzzleResetObject>("resetObjects", true, (r, d) =>
            {
                var parent = r.transform.parent;
                d["parentPath"] = parent == null ? null : VehicleDump.Path(parent, root);
                d["parentChain"] = parent == null ? null : TrainDump.Chain(parent);
            });
            All<BoatGroupSpawner>("boats", false);
            All<WakeAIZ>("wakes", false);
            All<TriggerRadiation>("radiation", true, (t, d) =>
            {
                d["$interestLayers"] = t.InterestLayers.value;
                d["$layer"] = t.gameObject.layer;
            });
            All<TriggerSafeZone>("safezones", true);
            All<MonumentInfo>("monuments", false, (m, d) =>
            {
                d["boundsCenter"] = TrainDump.V(m.Bounds.center);
                d["boundsSize"] = TrainDump.V(m.Bounds.size);
                d["type"] = (int)m.Type;
                d["tier"] = (int)m.Tier;
                d["displayToken"] = m.displayPhrase?.token;
                d["displayEnglish"] = m.displayPhrase?.english;
            });
            All<PowerlinePowergridAccessPointSpawn>("powerlines", false);
            var points = go.GetComponentsInChildren<BaseSpawnPoint>(true).Where(p => p.spawnPointType != 0).Select(p => One(p, false)).ToList<object>();
            if (points.Count > 0) rec["spawnpoints"] = points;
            return rec;
        }
    }
}
