using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>items.json and blueprints.json from ItemManager (populated by Bootstrap.StartupShared → ItemManager.Initialize).</summary>
    internal static class ItemDump
    {
        public static void Items(Out o)
        {
            var ser = new Ser();
            var list = new List<object>();
            var index = ItemManager.itemList.Select((d, i) => (d, i)).ToDictionary(p => p.d, p => p.i);
            foreach (var def in ItemManager.itemList.OrderBy(d => d.itemid))
            {
                var d = ser.Fields(def);
                // Rows are sorted by itemid; lists built by scanning itemList (FishLookup.BaitItems) need its order.
                d["itemListIndex"] = index[def];
                d["researchCost"] = Game.Try(() => ResearchTable.ScrapForResearch(def));
                d["hasBlueprint"] = ItemManager.FindBlueprint(def) != null;
                d["components"] = Components(ser, def.gameObject);
                // "components" is sorted; itemMods' own order decides which mod takes a uid first.
                d["itemModOrder"] = def.itemMods?.Where(m => m != null).Select(m => (object)m.GetType().Name).ToList();
                var held = Linked<HeldEntity>(def.GetComponent<ItemModEntity>()?.entityPrefab);
                if (held != null) d["heldEntity"] = held;
                var projectile = Linked<Projectile>(def.GetComponent<ItemModProjectile>()?.projectileObject);
                if (projectile != null) d["projectile"] = projectile;
                list.Add(d);
            }
            o.Write("items.json", list, list.Count);
        }

        public static void Blueprints(Out o)
        {
            var ser = new Ser();
            var list = new List<object>();
            foreach (var bp in ItemManager.bpList.Where(b => b != null && b.targetItem != null).OrderBy(b => b.targetItem.itemid))
            {
                var d = ser.Fields(bp);
                d["$item"] = bp.targetItem.shortname;
                d["$itemid"] = bp.targetItem.itemid;
                // Effective values under the current era/gamemode; the raw fields above are the authored ones.
                d["effectiveCraftTime"] = Game.Try(() => bp.GetCraftTime());
                d["effectiveWorkbenchLevel"] = Game.Try(() => bp.GetWorkbenchLevel());
                d["researchCost"] = Game.Try(() => ResearchTable.ScrapForResearch(bp.targetItem));
                list.Add(d);
            }
            var tree = Out.Obj();
            tree["blueprints"] = list;
            // ItemDefinition.Blueprint also holds non-craftable ones (components: repair, recycle).
            tree["itemBlueprints"] = ItemManager.itemList
                .Select(i => i.Blueprint)
                .Where(b => b != null && !b.userCraftable && b.targetItem != null)
                .OrderBy(b => b.targetItem.itemid)
                .Select(b =>
                {
                    var d = ser.Fields(b);
                    d["$item"] = b.targetItem.shortname;
                    d["$itemid"] = b.targetItem.itemid;
                    return (object)d;
                })
                .ToList();
            tree["defaultBlueprints"] = ItemManager.defaultBlueprints?.OrderBy(i => i).ToList();
            o.Write("blueprints.json", tree, list.Count);
        }

        /// <summary>Every MonoBehaviour on the item's object except the definition and blueprint (dumped on their own); ItemMods and ItemModProjectile/Deployable included.</summary>
        private static List<object> Components(Ser ser, GameObject go)
        {
            return go.GetComponents<MonoBehaviour>()
                .Where(c => c != null && !(c is ItemDefinition) && !(c is ItemBlueprint))
                .Select(c => (object)ser.Expand(c))
                .OrderBy(c => (string)((SortedDictionary<string, object>)c)["$type"], System.StringComparer.Ordinal)
                .ToList();
        }

        /// <summary>The component of type T on the prefab a GameObjectRef points at, with fields below BaseEntity.</summary>
        private static object Linked<T>(GameObjectRef r) where T : Component
        {
            if (r == null || !r.isValid) return null;
            var go = r.Get();
            var c = go != null ? go.GetComponent<T>() : null;
            if (c == null) return null;
            var d = new Ser(maxDepth: 4).Expand(c);
            d["$prefab"] = r.resourcePath;
            return d;
        }
    }
}
