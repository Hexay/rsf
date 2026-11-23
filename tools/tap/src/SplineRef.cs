using System;
using System.Collections.Generic;
using System.Text;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// A scene TrainTrackSpline (no net id) as <c>{"spline": path}</c>, where path is exactly truth
    /// trains.json's <c>path</c> (tools/truth TrainDump: hierarchy names joined by '/', '@', the world
    /// position as x8 float bits joined by ',').
    /// </summary>
    internal static class SplineRef
    {
        public static void Append(StringBuilder sb, TrainTrackSpline s)
        {
            var names = new List<string>();
            for (var t = s.transform; t != null; t = t.parent) names.Add(t.name);
            names.Reverse();
            var p = s.transform.position;
            sb.Append("{\"spline\":");
            ProbeValue.Str(sb, string.Join("/", names) + "@" + Bits(p.x) + "," + Bits(p.y) + "," + Bits(p.z));
            sb.Append('}');
        }

        private static string Bits(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");
    }
}
