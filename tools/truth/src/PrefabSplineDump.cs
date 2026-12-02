using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// worldsplines.json: per entity prefab path (lowercase) with WorldSplines under it (a pool table's
    /// WalkingSpline), each spline's <c>path</c> below the root, <c>chain</c> (local poses, root first,
    /// as TrainDump), <c>lutInterval</c>, the input <c>points</c>/<c>tangents</c> and its
    /// <c>GetData()</c> (TrainDump.Data's shape). Floats as bits.
    /// </summary>
    internal static class PrefabSplineDump
    {
        public static void Splines(Out o)
        {
            var root = Out.Obj();
            int n = 0;
            foreach (var kv in Game.Entities())
            {
                var go = Game.Prefab(kv.Key);
                if (go == null) continue;
                var list = new List<object>();
                foreach (var s in go.GetComponentsInChildren<WorldSpline>(true))
                {
                    var d = s.GetData();
                    var rec = Out.Obj();
                    rec["path"] = VehicleDump.Path(s.transform, go.transform);
                    rec["chain"] = TrainDump.Chain(s.transform);
                    rec["lutInterval"] = TrainDump.Bits(s.lutInterval);
                    rec["points"] = Vs(d?.inputPoints);
                    rec["tangents"] = Vs(d?.inputTangents);
                    rec["data"] = d == null ? null : TrainDump.Data(d);
                    list.Add(rec);
                }
                if (list.Count == 0) continue;
                root[kv.Key.ToLowerInvariant()] = list;
                n += list.Count;
            }
            o.Write("worldsplines.json", root, n);
        }

        private static List<object> Vs(Vector3[] a)
        {
            var l = new List<object>();
            if (a != null) foreach (var v in a) l.Add(TrainDump.V(v));
            return l;
        }
    }
}
