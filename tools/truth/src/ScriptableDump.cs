using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// scriptables.json: every ScriptableObject an entity prefab's fields reference (the entities.json walk), keyed by
    /// the reference entities.json writes (<c>Type:name</c>), with its own fields expanded, e.g.
    /// VendingMachine.predictionConfig <c>DeliveryDroneConfig:CobaltDeliveryDroneConfig</c>. Plus what no entity field
    /// names: the recipes of a RecipeList, GestureCollection.Instance, its GestureConfigs and what decides their ownership, FishLookup.
    /// A cut list, an unreadable field or a clash among the latter fails the dump, after the file is written.
    /// </summary>
    internal static class ScriptableDump
    {
        public static void Scriptables(Out o)
        {
            var found = new SortedDictionary<string, ScriptableObject>(StringComparer.Ordinal);
            var problems = new List<string>();
            var clashes = new List<string>();
            void Add(ScriptableObject so)
            {
                if (so == null) return;
                var key = Ser.Ref(so);
                if (found.TryGetValue(key, out var had) && had != so) clashes.Add(key);
                found[key] = so;
            }
            // same depth and inlines as PrefabDump.Entities, so every reference there is a key here
            var walk = new Ser(maxDepth: 3, maxList: 1024, typeof(RecoilProperties), typeof(WaterCatcherCollectRate))
            {
                RefHook = uo =>
                {
                    if (uo is ScriptableObject so && !(uo is ItemDefinition)) Add(so);
                    return null;
                },
            };
            foreach (var e in Game.Entities())
            {
                var ent = Game.Prefab(e.Key)?.GetComponent<BaseEntity>();
                if (ent != null) walk.Fields(ent);
            }
            if (walk.Cut) problems.Add("an entity's list is over the walk's cap");
            // sounds share names; nothing reads them, so these are only logged
            if (clashes.Count > 0) Debug.Log("[rsf-truth] scriptables with a shared name, last one kept: " + string.Join(", ", clashes));
            clashes.Clear();

            foreach (var so in new List<ScriptableObject>(found.Values))
                if (so is RecipeList recipes) Recipes(recipes, Add);
            Gestures(GestureCollection.Instance, Add);
            Add(FishLookup.Instance);
            foreach (var key in clashes) problems.Add($"two objects named {key}");

            var tree = Out.Obj();
            foreach (var kv in found)
            {
                // a TechTreeData has more than 128 nodes
                var ser = new Ser(maxDepth: 4, maxList: 1024);
                tree[kv.Key] = ser.Expand(kv.Value);
                if (ser.Cut) problems.Add($"{kv.Key} has a list over the cap");
                if (ser.Unreadable != null) problems.Add($"{kv.Key}: {ser.Unreadable}");
            }
            o.Write("scriptables.json", tree, tree.Count);
            if (problems.Count > 0) throw new InvalidOperationException("scriptables.json: " + string.Join("; ", problems));
        }

        private static void Recipes(RecipeList list, Action<ScriptableObject> add)
        {
            foreach (var recipe in list.AllRecipes) add(recipe);
            if (list.AdditionalRecipeLists == null) return;
            foreach (var more in list.AdditionalRecipeLists) add(more);
        }

        private static void Gestures(GestureCollection all, Action<ScriptableObject> add)
        {
            if (all == null) throw new InvalidOperationException("no GestureCollection");
            add(all);
            foreach (var gesture in all.AllGestures)
            {
                if (gesture == null) continue;
                add(gesture);
                add(gesture.dlcItem);
                add(gesture.inventoryItem);
            }
        }
    }
}
