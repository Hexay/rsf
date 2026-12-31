using System;
using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// children.json: what `entity.spawn` (ConVar.Entity.svspawn) creates besides the entity itself —
    /// each prefab is spawned the same way (CreateEntity, Spawn, EntityParentSettings.TryDetachChildren,
    /// UpdateNetworkGroup) and every entity with a higher net id afterwards is one of its children
    /// (ServerInit spawns: mount points, fuel storage, map markers, privilege, io children). Each child's
    /// disk save (GetSaveCache) and pose relative to its parent (or to the root, when unparented) is
    /// recorded, then the root is killed and which children died with it is noted. Spawns that happen
    /// a frame or more later (Invoke) are not seen.
    /// </summary>
    internal static class ChildrenDump
    {
        public static void Children(Out o)
        {
            var origin = new Vector3(0f, TerrainMeta.HeightMap != null ? TerrainMeta.HeightMap.GetHeight(Vector3.zero) : 0f, 0f);
            var sea = Sea();
            var list = new List<object>();
            var failed = Out.Obj();
            List<object> gone = new List<object>(), none = new List<object>();
            foreach (var e in Game.Entities())
            {
                try
                {
                    var rec = One(e.Key, e.Value, origin, sea);
                    if (rec == null) { none.Add(e.Key); continue; }
                    list.Add(rec);
                    if ((bool)rec["rootGone"]) gone.Add(new object[] { e.Key, ((List<object>)rec["children"]).Count });
                }
                catch (Exception ex) { failed[e.Key] = ex.GetType().Name + ": " + ex.Message; }
            }
            var tree = Out.Obj();
            tree["origin"] = new[] { origin.x, origin.y, origin.z };
            tree["prefabs"] = list;
            tree["failed"] = failed;
            o.Write("children.json", tree, list.Count);
            var empty = Out.Obj();
            empty["sea"] = new[] { sea.x, sea.y, sea.z };
            empty["rootGone"] = gone;
            empty["none"] = none;
            o.Write("childrenempty.json", empty, gone.Count + none.Count);
        }

        /// <summary>Open water JunkPileWater.Spawn lets a pile live on: it kills one near a vehicle or on Monument topology.</summary>
        private static Vector3 Sea()
        {
            const float Step = 50f, Clear = 100f, Deep = 10f;
            const int Monument = 0x400;
            var half = TerrainMeta.Size.x / 2f - Step;
            for (var x = half; x > 0f; x -= Step)
                for (var z = -half; z <= half; z += Step)
                {
                    var p = new Vector3(x, 0f, z);
                    p.y = WaterLevel.GetWaterSurface(p, waves: false, volumes: false);
                    if (p.y - TerrainMeta.HeightMap.GetHeight(p) < Deep) continue;
                    if ((TerrainMeta.TopologyMap.GetTopology(p) & Monument) != 0) continue;
                    if (!Physics.CheckSphere(p, Clear, 1 << (int)Rust.Layer.Vehicle_Large)) return p;
                }
            throw new Exception("no open water for the water piles");
        }

        private static ulong MaxId()
        {
            ulong max = 0;
            foreach (var n in BaseNetworkable.serverEntities)
                if (n != null && n.net != null && n.net.ID.Value > max) max = n.net.ID.Value;
            return max;
        }

        private static SortedDictionary<string, object> One(string path, uint prefabID, Vector3 origin, Vector3 sea)
        {
            var before = MaxId();
            var water = GameManager.server.FindPrefab(path)?.GetComponent<JunkPileWater>() != null;
            var root = GameManager.server.CreateEntity(path, water ? sea : origin, Quaternion.identity);
            if (root == null) return null;
            // Entities nested in the prefab spawn after the root (BaseEntity.OnParentSpawning: Spawn,
            // then SetParent), so their first snapshot has no parent.
            var embedded = root.GetComponentsInChildren<BaseEntity>(true).ToDictionary(c => c, Prefab);
            root.Spawn();
            if (root.TryGetComponent<EntityParentSettings>(out var settings)) settings.TryDetachChildren(root);
            root.UpdateNetworkGroup();
            var made = BaseNetworkable.serverEntities
                .OfType<BaseEntity>()
                .Where(n => n != root && n.net != null && n.net.ID.Value > before)
                .OrderBy(n => n.net.ID.Value)
                .ToList();
            var rootGone = root.IsDestroyed;
            if (made.Count == 0 && !rootGone)
            {
                root.Kill();
                return null;
            }
            var index = new Dictionary<BaseEntity, int> { [root] = 0 };
            for (var i = 0; i < made.Count; i++) index[made[i]] = i + 1;
            var children = made.Select(c => Child(c, root, index, embedded.TryGetValue(c, out var pre) ? pre : null)).ToList();
            if (!rootGone) root.Kill();
            // Read every child before killing survivors: an elevator's kill takes its lift along.
            var dies = made.Select(c => c.IsDestroyed).ToList();
            for (var i = 0; i < made.Count; i++)
            {
                ((SortedDictionary<string, object>)children[i])["diesWithRoot"] = dies[i];
                if (!made[i].IsDestroyed) made[i].Kill();
            }
            var rec = Out.Obj();
            rec["path"] = path;
            rec["prefabID"] = prefabID;
            rec["rootGone"] = rootGone;
            rec["children"] = children;
            return rec;
        }

        /// <summary>
        /// An embedded child's pose as the prefab holds it before OnParentSpawning's
        /// SetParent(worldPositionStays): its local pose and the non-entity nodes between it and the
        /// entity it parents to, nearest that entity first (empty: SetParent keeps the local pose).
        /// </summary>
        private static SortedDictionary<string, object> Prefab(BaseEntity c)
        {
            var via = new List<float[]>();
            for (var t = c.transform.parent; t != null && !t.TryGetComponent<BaseEntity>(out _); t = t.parent)
            {
                Vector3 p = t.localPosition, s = t.localScale;
                var q = t.localRotation;
                via.Insert(0, new[] { p.x, p.y, p.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z });
            }
            Vector3 lp = c.transform.localPosition;
            var lq = c.transform.localRotation;
            var d = Out.Obj();
            d["via"] = via;
            d["local"] = new[] { lp.x, lp.y, lp.z, lq.x, lq.y, lq.z, lq.w };
            return d;
        }

        private static object Child(BaseEntity c, BaseEntity root, Dictionary<BaseEntity, int> index, SortedDictionary<string, object> prefab)
        {
            var parent = c.GetParentEntity();
            var d = Out.Obj();
            d["embedded"] = prefab != null;
            if (prefab != null) d["prefab"] = prefab;
            d["path"] = c.PrefabName;
            d["prefabID"] = c.prefabID;
            d["parent"] = parent != null && index.TryGetValue(parent, out var p) ? p : -1;
            d["bone"] = c.parentBone;
            var frame = parent != null ? parent.transform : root.transform;
            var pos = parent != null ? c.transform.localPosition : frame.InverseTransformPoint(c.transform.position);
            var rot = parent != null ? c.transform.localRotation : Quaternion.Inverse(frame.rotation) * c.transform.rotation;
            d["pos"] = new[] { pos.x, pos.y, pos.z };
            d["rot"] = new[] { rot.x, rot.y, rot.z, rot.w };
            d["group"] = c.net?.group?.ID;
            d["saved"] = c.enableSaving;
            d["save"] = string.Concat(c.GetSaveCache().ToArray().Select(b => b.ToString("x2")));
            return d;
        }
    }
}
