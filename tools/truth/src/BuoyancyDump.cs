using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// buoyancy.json: per entity prefab and item world model path, every <c>Buoyancy</c> (server prefab, after PreProcess's
    /// <c>SavePointData</c>) with its serialized fields, private <c>pointData</c> as stored and <c>points</c> in
    /// order (each with <c>$siblings</c>, its sibling-index chain); and every <c>PaddlingPool</c>'s water fields and its WaterVolume's prefab state (an instance keeps
    /// each child's template <c>activeSelf</c>). Floats are f32 bits as hex (WorldBoundsDump.Bits).
    /// </summary>
    internal static class BuoyancyDump
    {
        private static readonly System.Reflection.FieldInfo PointData =
            typeof(Buoyancy).GetField("pointData", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);

        public static void Prefabs(Out o)
        {
            var prefabs = Out.Obj();
            var paths = new SortedSet<string>(System.StringComparer.Ordinal);
            foreach (var e in Game.Entities()) paths.Add(e.Key);
            foreach (var path in WorldModels()) paths.Add(path);
            foreach (var key in paths)
            {
                var go = Game.Prefab(key);
                if (go == null) continue;
                var entry = Out.Obj();
                var bs = new List<object>();
                foreach (var b in go.GetComponentsInChildren<Buoyancy>(true)) bs.Add(OneBuoyancy(b, go.transform));
                if (bs.Count > 0) entry["buoyancy"] = bs;
                var pools = new List<object>();
                foreach (var p in go.GetComponentsInChildren<PaddlingPool>(true)) pools.Add(OnePool(p, go.transform));
                if (pools.Count > 0) entry["paddlingPool"] = pools;
                if (entry.Count > 0) prefabs[key] = entry;
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            o.Write("buoyancy.json", tree, prefabs.Count);
        }

        /// <summary>Every item's world models (`Item.GetWorldModel`): what a DroppedItem carries under its root.</summary>
        private static IEnumerable<string> WorldModels()
        {
            foreach (var def in ItemManager.itemList)
            {
                if (def.worldModelPrefab != null && def.worldModelPrefab.isValid) yield return def.worldModelPrefab.resourcePath;
                foreach (var o in def.worldModelOverrides ?? new ItemDefinition.OverrideWorldModel[0])
                    if (o.worldModel != null && o.worldModel.isValid) yield return o.worldModel.resourcePath;
            }
        }

        private static SortedDictionary<string, object> OneBuoyancy(Buoyancy b, Transform root)
        {
            var d = Out.Obj();
            d["$path"] = Path(root, b.transform);
            d["$nodes"] = Nodes(root, b.transform);
            d["buoyancyScale"] = WorldBoundsDump.Bits(b.buoyancyScale);
            d["scaleForceWithMass"] = b.scaleForceWithMass;
            d["doEffects"] = b.doEffects;
            d["flowMovementScale"] = WorldBoundsDump.Bits(b.flowMovementScale);
            d["requiredSubmergedFraction"] = WorldBoundsDump.Bits(b.requiredSubmergedFraction);
            d["useUnderwaterDrag"] = b.useUnderwaterDrag;
            d["underwaterDrag"] = WorldBoundsDump.Bits(b.underwaterDrag);
            d["wavesEffect"] = WorldBoundsDump.Bits(b.wavesEffect);
            d["FlowForceDisabled"] = b.FlowForceDisabled;
            var impacts = new List<object>();
            foreach (var r in b.waterImpacts ?? new GameObjectRef[0]) impacts.Add(r != null ? r.resourcePath : null);
            d["waterImpacts"] = impacts;
            d["rigidBody"] = b.rigidBody != null ? Path(root, b.rigidBody.transform) : null;
            var data = new List<object>();
            if (PointData.GetValue(b) is Buoyancy.BuoyancyPointData[] pd)
                foreach (var p in pd)
                    data.Add(new SortedDictionary<string, object>(System.StringComparer.Ordinal)
                    {
                        ["localPosition"] = WorldBoundsDump.V(p.localPosition), ["rootToPoint"] = WorldBoundsDump.V(p.rootToPoint),
                    });
            d["pointData"] = data;
            var points = new List<object>();
            foreach (var p in b.points ?? new BuoyancyPoint[0])
                points.Add(p == null ? null : new SortedDictionary<string, object>(System.StringComparer.Ordinal)
                {
                    ["buoyancyForce"] = WorldBoundsDump.Bits(p.buoyancyForce), ["size"] = WorldBoundsDump.Bits(p.size),
                    ["waveScale"] = WorldBoundsDump.Bits(p.waveScale), ["waveFrequency"] = WorldBoundsDump.Bits(p.waveFrequency),
                    ["doSplashEffects"] = p.doSplashEffects, ["$path"] = Path(root, p.transform),
                    ["$siblings"] = Siblings(root, p.transform),
                });
            d["points"] = points;
            return d;
        }

        private static SortedDictionary<string, object> OnePool(PaddlingPool p, Transform root)
        {
            var d = Out.Obj();
            d["$path"] = Path(root, p.transform);
            d["minimumWaterHeight"] = WorldBoundsDump.Bits(p.minimumWaterHeight);
            d["maximumWaterHeight"] = WorldBoundsDump.Bits(p.maximumWaterHeight);
            d["alignWaterUp"] = p.alignWaterUp;
            d["poolWaterVolume"] = p.poolWaterVolume != null ? Path(root, p.poolWaterVolume) : null;
            d["poolWaterVolumeLocalPosition"] = p.poolWaterVolume != null ? WorldBoundsDump.V(p.poolWaterVolume.localPosition) : null;
            var wv = p.waterVolume;
            if (wv != null)
                d["waterVolume"] = new SortedDictionary<string, object>(System.StringComparer.Ordinal)
                {
                    ["$path"] = Path(root, wv.transform), ["waterEnabled"] = wv.waterEnabled,
                    ["activeSelf"] = wv.gameObject.activeSelf, ["activeAtInstantiate"] = ActiveBelow(root, wv.transform),
                    ["enabled"] = wv.enabled,
                    ["waterBoundsCenter"] = WorldBoundsDump.V(wv.WaterBounds.center), ["waterBoundsSize"] = WorldBoundsDump.V(wv.WaterBounds.size),
                };
            else d["waterVolume"] = null;
            return d;
        }

        // A prefab asset's activeInHierarchy is always false; an instance under an active root takes every activeSelf below it.
        private static bool ActiveBelow(Transform root, Transform t)
        {
            for (; t != null && t != root; t = t.parent)
                if (!t.gameObject.activeSelf) return false;
            return true;
        }

        /// The transforms below the root down to <paramref name="t"/>, root side first, with their local TRS.
        private static List<object> Nodes(Transform root, Transform t)
        {
            var nodes = new List<object>();
            for (; t != null && t != root; t = t.parent)
                nodes.Add(new SortedDictionary<string, object>(System.StringComparer.Ordinal)
                {
                    ["name"] = t.name, ["localPosition"] = WorldBoundsDump.V(t.localPosition),
                    ["localRotation"] = WorldBoundsDump.Q(t.localRotation), ["localScale"] = WorldBoundsDump.V(t.localScale),
                });
            nodes.Reverse();
            return nodes;
        }

        /// <c>GetSiblingIndex</c> of each transform below the root down to <paramref name="t"/>, root side first:
        /// ordered lexicographically they give the prefab's pre-order, the order Instantiate wakes (and Starts) components.
        private static List<object> Siblings(Transform root, Transform t)
        {
            var path = new List<object>();
            for (; t != null && t != root; t = t.parent) path.Add(t.GetSiblingIndex());
            path.Reverse();
            return path;
        }

        private static string Path(Transform root, Transform t)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.name);
            parts.Reverse();
            return string.Join("/", parts);
        }
    }
}
