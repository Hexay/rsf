using System.Collections;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// gen2.json's root motion (<see cref="Gen2Dump"/>): every <c>RootMotionData</c> an FSM's
    /// serialized fields reach, as <c>rootMotionRefs</c> (field path, probe-style
    /// <c>turnAndRun.TurnLeft</c>, list items <c>.i</c> → asset name) and the shared
    /// <c>rootMotion</c> table: the in-place clip's name/length/frameRate (what
    /// <c>RootMotionPlayer.PlayServerState</c>'s GetAnimHash/GetAnimLength read) and the four
    /// motion curves (<c>Step</c>'s Evaluate inputs: keys, wrap modes).
    /// </summary>
    internal static class Gen2RootMotion
    {
        public static void Collect(object o, string prefix, int depth, SortedDictionary<string, object> refs,
            SortedDictionary<string, object> table, HashSet<object> seen)
        {
            if (o == null || depth > 4 || !seen.Add(o)) return;
            foreach (var f in Ser.FieldsOf(o.GetType()))
            {
                var path = prefix + f.Name;
                var v = f.GetValue(o);
                if (v is RootMotionData rm) Add(rm, path, refs, table);
                else if (v is IEnumerable seq && !(v is string) && !(v is Object))
                {
                    var i = 0;
                    foreach (var x in seq)
                    {
                        if (x is RootMotionData r) Add(r, path + "." + i, refs, table);
                        else if (x != null && !(x is Object) && !x.GetType().IsPrimitive) Collect(x, path + "." + i + ".", depth + 1, refs, table, seen);
                        i++;
                    }
                }
                else if (v != null && !(v is Object) && !v.GetType().IsValueType && !(v is string)) Collect(v, path + ".", depth + 1, refs, table, seen);
            }
        }

        private static void Add(RootMotionData rm, string path, SortedDictionary<string, object> refs, SortedDictionary<string, object> table)
        {
            if (!Ser.Alive(rm)) return;
            refs[path] = rm.name;
            if (table.ContainsKey(rm.name)) return;
            var r = Out.Obj();
            r["inPlaceAnimation"] = InPlace(InPlaceField.GetValue(rm) as Object);
            r["xMotionCurve"] = Curve(rm.xMotionCurve);
            r["yMotionCurve"] = Curve(rm.yMotionCurve);
            r["zMotionCurve"] = Curve(rm.zMotionCurve);
            r["yRotationCurve"] = Curve(rm.yRotationCurve);
            table[rm.name] = r;
        }

        // AnimationClip lives in UnityEngine.AnimationModule, which the mod doesn't reference
        private static readonly System.Reflection.FieldInfo InPlaceField = typeof(RootMotionData).GetField("inPlaceAnimation");

        private static object InPlace(Object clip)
        {
            if (clip == null) return null;
            var t = clip.GetType();
            var r = Out.Obj();
            r["name"] = clip.name;
            r["length"] = t.GetProperty("length")?.GetValue(clip);
            r["frameRate"] = t.GetProperty("frameRate")?.GetValue(clip);
            return r;
        }

        private static object Curve(AnimationCurve c)
        {
            if (c == null) return null;
            var keys = new List<object>();
            foreach (var k in c.keys)
                keys.Add(new List<object> { k.time, k.value, k.inTangent, k.outTangent, k.inWeight, k.outWeight, k.weightedMode.ToString() });
            var r = Out.Obj();
            r["keys"] = keys;
            r["preWrapMode"] = c.preWrapMode.ToString();
            r["postWrapMode"] = c.postWrapMode.ToString();
            return r;
        }
    }
}
