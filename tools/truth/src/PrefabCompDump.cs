using System;
using System.Collections;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// prefabcomps.json: per entity prefab, <c>BaseEntity.Components</c> (EntityComponentBase,
    /// GetComponentsInChildren(true) order) and the IOnParentSpawning targets
    /// <c>BroadcastOnParentSpawning</c> walks (same order; <c>active</c> = every node below the root
    /// activeSelf, as on an instance, whose root CreatePrefab activates).
    /// prefabattributes.json: <c>PrefabAttribute.server</c>'s library, per prefabID the
    /// AttributeCollection's lists keyed by indexed type, in Add order.
    /// </summary>
    internal static class PrefabCompDump
    {
        public static void PrefabComps(Out o)
        {
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                if (go == null) continue;
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["entityComponents"] = Entries(go, go.GetComponentsInChildren<EntityComponentBase>(true));
                rec["onParentSpawning"] = Entries(go, go.GetComponentsInChildren<IOnParentSpawning>(true));
                list.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = list;
            o.Write("prefabcomps.json", tree, list.Count);
        }

        private static List<object> Entries<T>(GameObject root, T[] comps)
        {
            var list = new List<object>();
            foreach (var c in comps)
            {
                var t = ((Component)(object)c).transform;
                var d = Out.Obj();
                d["type"] = c.GetType().Name;
                d["path"] = VehicleDump.Path(t, root.transform);
                d["active"] = ActiveBelowRoot(t, root.transform);
                list.Add(d);
            }
            return list;
        }

        internal static bool ActiveBelowRoot(Transform t, Transform root)
        {
            for (; t != null && t != root; t = t.parent)
                if (!t.gameObject.activeSelf) return false;
            return true;
        }

        public static void PrefabAttributes(Out o)
        {
            // Library.Find's warmup loads a prefab (and adds its attributes) on first use: load every entity first.
            foreach (var e in Game.Entities()) Game.Prefab(e.Key);
            var names = Game.StringPoolById();
            var ser = new Ser(maxDepth: 3, maxList: 64);
            // private: Library.prefabs, AttributeCollection.attributes
            var prefabs = (IDictionary)HarmonyLib.AccessTools.Field(typeof(PrefabAttribute.Library), "prefabs").GetValue(PrefabAttribute.server);
            var attrField = HarmonyLib.AccessTools.Field(typeof(PrefabAttribute.AttributeCollection), "attributes");
            var list = new List<object>();
            foreach (DictionaryEntry p in prefabs)
            {
                var id = (uint)p.Key;
                var byType = Out.Obj();
                foreach (DictionaryEntry a in (IDictionary)attrField.GetValue(p.Value))
                {
                    var attrs = new List<object>();
                    foreach (PrefabAttribute pa in (IList)a.Value)
                    {
                        var d = ser.Expand(pa);
                        d["$hierachyName"] = pa.hierachyName;
                        d["$localName"] = pa.localName;
                        d["$localScale"] = ser.Value(pa.localScale);
                        d["$worldForward"] = ser.Value(pa.worldForward);
                        attrs.Add(d);
                    }
                    // Find(Type) adds an empty list for every type looked up: keep only filled ones
                    if (attrs.Count > 0) byType[((Type)a.Key).Name] = attrs;
                }
                if (byType.Count == 0) continue;
                var rec = Out.Obj();
                rec["prefabID"] = id;
                rec["path"] = names.TryGetValue(id, out var n) ? n : null;
                rec["attributes"] = byType;
                list.Add(rec);
            }
            list.Sort((a, b) => ((uint)((SortedDictionary<string, object>)a)["prefabID"]).CompareTo((uint)((SortedDictionary<string, object>)b)["prefabID"]));
            var tree = Out.Obj();
            tree["prefabs"] = list;
            o.Write("prefabattributes.json", tree, list.Count);
        }
    }
}
