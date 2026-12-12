using System.Collections.Generic;
using FIMSpace.FProceduralAnimation;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// legs.json: every LegsAnimator on the RidableHorse prefab (its serialized configuration: legs,
    /// hips, modules inlined, step/raycast settings; Transforms as <c>{"$transform": path}</c> under the
    /// prefab root) and the prefab's Transform tree (path, parent, local TRS, activeSelf) for the bones.
    /// </summary>
    internal static class LegsDump
    {
        private const string Prefab = "assets/content/vehicles/horse/ridablehorse.prefab";

        public static void Legs(Out o)
        {
            var go = GameManager.server.FindPrefab(Prefab);
            if (go == null)
            {
                o.Errors["legs"] = "no prefab " + Prefab;
                return;
            }
            var root = go.transform;
            var ser = new Ser(maxDepth: 8, maxList: 512, typeof(LegsAnimatorControlModuleBase), typeof(LegMotionSettingsPreset))
            {
                RefHook = u => u is Transform t ? new SortedDictionary<string, object> { ["$transform"] = VehicleDump.Path(t, root) } : null,
            };
            var animators = new List<object>();
            foreach (var la in go.GetComponentsInChildren<LegsAnimator>(true))
            {
                var d = ser.Expand(la);
                d["$path"] = VehicleDump.Path(la.transform, root);
                d["$enabled"] = la.enabled;
                animators.Add(d);
            }
            var nodes = new List<object>();
            foreach (var t in go.GetComponentsInChildren<Transform>(true))
            {
                var n = Out.Obj();
                n["path"] = VehicleDump.Path(t, root);
                n["parent"] = t == root ? null : VehicleDump.Path(t.parent, root);
                n["localPosition"] = ser.Value(t.localPosition);
                n["localRotation"] = ser.Value(t.localRotation);
                n["localScale"] = ser.Value(t.localScale);
                n["activeSelf"] = t.gameObject.activeSelf;
                nodes.Add(n);
            }
            var r = Out.Obj();
            r["prefab"] = Prefab;
            r["legsAnimators"] = animators;
            r["nodes"] = nodes;
            o.Write("legs.json", r, animators.Count);
        }
    }
}
