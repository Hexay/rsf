using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// envvolumes.&lt;size&gt;.&lt;seed&gt;.json: every EnvironmentVolume of the loaded world (scene and
    /// spawned entities, inactive included), sorted by `$place`: Type/NetworkType flags, Center/Size,
    /// IsDynamic, its trigger collider (what EnvironmentManager.Check's overlap finds; Awake's
    /// UpdateTrigger takes the GameObject's first Collider, else adds a box, and resizes a box to
    /// Center/Size), layer and world pose, all floats as bits; `$entity` = the owning entity's prefab.
    /// envvolumes.json: the same per entity prefab, pose relative to the prefab root; `collider` null
    /// = none on the template (Awake adds the box).
    /// </summary>
    internal static class EnvVolumeDump
    {
        public static void Scene(Out o)
        {
            var list = new List<SortedDictionary<string, object>>();
            foreach (var v in Object.FindObjectsByType<EnvironmentVolume>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var t = v.transform;
                var d = Volume(v);
                d["$path"] = VehicleDump.Path(t, null);
                d["$place"] = "/" + d["$path"] + "@" + string.Join(",", WorldBoundsDump.V(t.position));
                d["$root"] = t.root.name;
                d["$active"] = v.isActiveAndEnabled;
                var ent = v.GetComponentInParent<BaseEntity>(true);
                d["$entity"] = ent != null ? ent.PrefabName : null;
                d["position"] = WorldBoundsDump.V(t.position);
                d["rotation"] = WorldBoundsDump.Q(t.rotation);
                d["lossyScale"] = WorldBoundsDump.V(t.lossyScale);
                list.Add(d);
            }
            var tree = Out.Obj();
            tree["volumes"] = list.OrderBy(d => (string)d["$place"], System.StringComparer.Ordinal).Cast<object>().ToList();
            o.Write($"envvolumes.{World.Size}.{World.Seed}.json", tree, list.Count);
        }

        public static void Prefabs(Out o)
        {
            var prefabs = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null) continue;
                var vols = go.GetComponentsInChildren<EnvironmentVolume>(true);
                if (vols.Length == 0) continue;
                var root = go.transform;
                var list = new List<object>();
                foreach (var v in vols)
                {
                    var t = v.transform;
                    var d = Volume(v);
                    d["$path"] = VehicleDump.Path(t, root);
                    d["$activeSelf"] = v.gameObject.activeSelf;
                    d["localPosition"] = WorldBoundsDump.V(root.InverseTransformPoint(t.position));
                    d["localRotation"] = WorldBoundsDump.Q(Quaternion.Inverse(root.rotation) * t.rotation);
                    d["localScale"] = WorldBoundsDump.V(t.localScale);
                    list.Add(d);
                }
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["volumes"] = list;
                prefabs.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            o.Write("envvolumes.json", tree, prefabs.Count);
        }

        private static SortedDictionary<string, object> Volume(EnvironmentVolume v)
        {
            var d = Out.Obj();
            d["type"] = (int)v.Type;
            d["typeNames"] = v.Type.ToString();
            d["networkType"] = (int)v.NetworkType;
            d["center"] = WorldBoundsDump.V(v.Center);
            d["size"] = WorldBoundsDump.V(v.Size);
            d["isDynamic"] = v.IsDynamic;
            d["layer"] = v.gameObject.layer;
            d["collider"] = Collider(v.trigger != null ? v.trigger : v.GetComponent<Collider>());
            return d;
        }

        private static object Collider(Collider c)
        {
            if (c == null) return null;
            var d = Out.Obj();
            d["type"] = c.GetType().Name;
            d["enabled"] = c.enabled;
            d["isTrigger"] = c.isTrigger;
            switch (c)
            {
                case BoxCollider b:
                    d["center"] = WorldBoundsDump.V(b.center);
                    d["size"] = WorldBoundsDump.V(b.size);
                    break;
                case SphereCollider s:
                    d["center"] = WorldBoundsDump.V(s.center);
                    d["radius"] = WorldBoundsDump.Bits(s.radius);
                    break;
                case CapsuleCollider k:
                    d["center"] = WorldBoundsDump.V(k.center);
                    d["radius"] = WorldBoundsDump.Bits(k.radius);
                    d["height"] = WorldBoundsDump.Bits(k.height);
                    d["direction"] = k.direction;
                    break;
                case MeshCollider m:
                    d["mesh"] = m.sharedMesh != null ? m.sharedMesh.name : null;
                    d["convex"] = m.convex;
                    break;
            }
            return d;
        }
    }
}
