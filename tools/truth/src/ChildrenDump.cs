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
            var list = new List<object>();
            var failed = Out.Obj();
            foreach (var e in Game.Entities())
            {
                try
                {
                    var rec = One(e.Key, e.Value, origin);
                    if (rec != null) list.Add(rec);
                }
                catch (Exception ex) { failed[e.Key] = ex.GetType().Name + ": " + ex.Message; }
            }
            var tree = Out.Obj();
            tree["origin"] = new[] { origin.x, origin.y, origin.z };
            tree["prefabs"] = list;
            tree["failed"] = failed;
            o.Write("children.json", tree, list.Count);
        }

        private static ulong MaxId()
        {
            ulong max = 0;
            foreach (var n in BaseNetworkable.serverEntities)
                if (n != null && n.net != null && n.net.ID.Value > max) max = n.net.ID.Value;
            return max;
        }

        private static SortedDictionary<string, object> One(string path, uint prefabID, Vector3 origin)
        {
            var before = MaxId();
            var root = GameManager.server.CreateEntity(path, origin, Quaternion.identity);
            if (root == null) return null;
            // Entities nested in the prefab spawn after the root (BaseEntity.OnParentSpawning: Spawn,
            // then SetParent), so their first snapshot has no parent.
            var embedded = new HashSet<BaseEntity>(root.GetComponentsInChildren<BaseEntity>(true));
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
            var children = made.Select(c => Child(c, root, index, embedded.Contains(c))).ToList();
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

        private static object Child(BaseEntity c, BaseEntity root, Dictionary<BaseEntity, int> index, bool embedded)
        {
            var parent = c.GetParentEntity();
            var d = Out.Obj();
            d["embedded"] = embedded;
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
