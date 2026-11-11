using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// plants.json: every GrowableEntity prefab (`prefabs`: path → its PlantProperties name) and each
    /// PlantProperties inlined with its GrowableGeneProperties (`properties`: name → fields). Curves
    /// are `[time, value, inTangent, outTangent]` keys; `$curveModes` names any curve whose keys are
    /// weighted or whose wrap modes are not clamp (math::curve ports only the plain case).
    /// </summary>
    internal static class PlantDump
    {
        public static void Plants(Out o)
        {
            var ser = new Ser(maxDepth: 6, maxList: 64, typeof(PlantProperties), typeof(GrowableGeneProperties));
            var prefabs = Out.Obj();
            var props = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var g = go == null ? null : go.GetComponent<GrowableEntity>();
                if (g == null || g.Properties == null) continue;
                var rec = Out.Obj();
                rec["prefabID"] = e.Value;
                rec["properties"] = g.Properties.name;
                rec["sourceItem"] = Ser.Ref(g.SourceItemDef);
                prefabs[e.Key] = rec;
                if (props.ContainsKey(g.Properties.name)) continue;
                var d = ser.Expand(g.Properties);
                d["$curveModes"] = CurveModes(g.Properties);
                props[g.Properties.name] = d;
            }
            var root = Out.Obj();
            root["prefabs"] = prefabs;
            root["properties"] = props;
            o.Write("plants.json", root, prefabs.Count);
        }

        private static List<object> CurveModes(PlantProperties p)
        {
            var odd = new List<object>();
            var curves = new Dictionary<string, AnimationCurve>
            {
                ["timeOfDayHappiness"] = p.timeOfDayHappiness,
                ["temperatureHappiness"] = p.temperatureHappiness,
                ["temperatureWaterRequirementMultiplier"] = p.temperatureWaterRequirementMultiplier,
                ["fruitVisualScaleCurve"] = p.fruitVisualScaleCurve,
            };
            foreach (var kv in curves)
            {
                var c = kv.Value;
                if (c == null) continue;
                var weighted = false;
                foreach (var k in c.keys) weighted |= k.weightedMode != WeightedMode.None;
                if (weighted || c.preWrapMode > WrapMode.Once || c.postWrapMode > WrapMode.Once)
                    odd.Add(kv.Key + ":" + c.preWrapMode + "/" + c.postWrapMode + (weighted ? "/weighted" : ""));
            }
            return odd;
        }
    }
}
