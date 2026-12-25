using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// scriptables.json: every ScriptableObject an entity prefab's fields reference (the entities.json walk), keyed by
    /// the reference entities.json writes (<c>Type:name</c>), with its own fields expanded, e.g.
    /// VendingMachine.predictionConfig <c>DeliveryDroneConfig:CobaltDeliveryDroneConfig</c>.
    /// </summary>
    internal static class ScriptableDump
    {
        public static void Scriptables(Out o)
        {
            var found = new SortedDictionary<string, ScriptableObject>(StringComparer.Ordinal);
            // same walk and inlines as PrefabDump.Entities, so every key here is a value there
            var walk = new Ser(maxDepth: 3, maxList: 64, typeof(RecoilProperties), typeof(WaterCatcherCollectRate))
            {
                RefHook = uo =>
                {
                    if (uo is ScriptableObject so && !(uo is ItemDefinition)) found[Ser.Ref(so)] = so;
                    return null;
                },
            };
            foreach (var e in Game.Entities())
            {
                var ent = Game.Prefab(e.Key)?.GetComponent<BaseEntity>();
                if (ent != null) walk.Fields(ent);
            }
            // a TechTreeData has more than 128 nodes
            var ser = new Ser(maxDepth: 4, maxList: 1024);
            // no entity field names a Recipe, only a RecipeList does
            foreach (var list in new List<ScriptableObject>(found.Values))
                if (list is RecipeList recipes)
                    foreach (var recipe in recipes.AllRecipes)
                        if (recipe != null) found[Ser.Ref(recipe)] = recipe;
            var tree = Out.Obj();
            foreach (var kv in found)
            {
                tree[kv.Key] = Game.Try(() => ser.Expand(kv.Value));
                if (ser.Cut) throw new InvalidOperationException($"scriptables.json: {kv.Key} has a list over the cap, raise maxList");
            }
            o.Write("scriptables.json", tree, tree.Count);
        }
    }
}
