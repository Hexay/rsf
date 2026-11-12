using System;
using System.Collections.Generic;
using System.Text;
using HarmonyLib;
using Rust.Ai.Gen2;
using Rust.Ai.Gen2.Nav;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// rsf-nav's oracle (`RSF_TAP_NAV=1`, with probes armed): every `RustNavmesh` query's inputs, out
    /// params and result as a probe record. Typed postfixes, since only `ref`-declared parameters see
    /// the callee's out writes (a generic `__args` finalizer made SamplePosition return zeros).
    /// </summary>
    internal static class NavTap
    {
        public static void Patch(Harmony h)
        {
            var t = typeof(RustNavmesh);
            void P(string name, Type[] ps, string pre, string post)
            {
                var m = AccessTools.Method(t, name, ps);
                if (m == null) { Debug.LogWarning("[rsf-tap] nav: no " + name); return; }
                h.Patch(m, prefix: pre == null ? null : new HarmonyMethod(typeof(NavTap), pre), postfix: new HarmonyMethod(typeof(NavTap), post));
            }
            var u = typeof(ulong).MakeByRefType();
            var hit = typeof(NavHit).MakeByRefType();
            P("SamplePositionPoly", new[] { typeof(NavVector3), hit, typeof(Vector3), u, typeof(bool), typeof(bool) }, null, nameof(Sample));
            P("Raycast", new[] { u, typeof(NavVector3), typeof(NavVector3), hit, typeof(bool) }, nameof(PreRef), nameof(Ray));
            P("CalculatePath", new[] { u, typeof(NavVector3), typeof(NavVector3), typeof(RustNavMeshPath), typeof(bool) }, nameof(PreRef), nameof(Path));
            P("FindDonutPointsInCircle", new[] { u, typeof(NavVector3), typeof(float), typeof(float), typeof(float), typeof(int), typeof(List<NavVector3>), typeof(bool) }, nameof(PreDonut), nameof(Donut));
            NavTileTap.Patch(h);
            Debug.Log("[rsf-tap] nav: RustNavmesh queries, tile and door-flag changes recorded");
        }

        internal static void Kv(StringBuilder sb, ref bool first, string k, object v)
        {
            if (!first) sb.Append(',');
            first = false;
            ProbeValue.Str(sb, k);
            sb.Append(':');
            ProbeValue.Append(sb, v);
        }

        private static List<Vector3> Values(List<NavVector3> l, int from)
        {
            var r = new List<Vector3>();
            for (var i = from; i < l.Count; i++) r.Add(l[i].Value);
            return r;
        }

        internal const string Fn ="Rust.Ai.Gen2.Nav.RustNavmesh.";

        // NavMeshPathStatus lives in UnityEngine.AIModule, which the tap doesn't reference
        private static readonly System.Reflection.FieldInfo Status = AccessTools.Field(typeof(RustNavMeshPath), "status");

        private static void Sample(RustNavmesh __instance, bool __result, NavVector3 position, ref NavHit hit, Vector3 extents, ref ulong nearestPolyRef, bool includeGatedDoorPolys, bool allowNpcDoors)
        {
            var (h, r) = (hit, nearestPolyRef);
            var nav = __instance.debugName;
            ProbeTap.Raw(Fn + "SamplePositionPoly", sb =>
            {
                var f = true;
                Kv(sb, ref f, "nav", nav);
                Kv(sb, ref f, "position", position.Value);
                Kv(sb, ref f, "extents", extents);
                Kv(sb, ref f, "includeGatedDoorPolys", includeGatedDoorPolys);
                Kv(sb, ref f, "allowNpcDoors", allowNpcDoors);
                Kv(sb, ref f, "hit", h.position.Value);
                Kv(sb, ref f, "poly", r);
                Kv(sb, ref f, "ret", __result);
            });
        }

        private static void PreRef(ref ulong startRef, out ulong __state) => __state = startRef;

        private static void Ray(RustNavmesh __instance, bool __result, ulong __state, ref ulong startRef, NavVector3 startPos, NavVector3 endPos, ref NavHit hit, bool allowNpcDoors)
        {
            var (h, r) = (hit, startRef);
            var nav = __instance.debugName;
            ProbeTap.Raw(Fn + "Raycast", sb =>
            {
                var f = true;
                Kv(sb, ref f, "nav", nav);
                Kv(sb, ref f, "startRef", __state);
                Kv(sb, ref f, "start", startPos.Value);
                Kv(sb, ref f, "end", endPos.Value);
                Kv(sb, ref f, "allowNpcDoors", allowNpcDoors);
                Kv(sb, ref f, "outRef", r);
                Kv(sb, ref f, "hit", h.position.Value);
                Kv(sb, ref f, "normal", h.normal.Value);
                Kv(sb, ref f, "ret", __result);
            });
        }

        private static void Path(RustNavmesh __instance, bool __result, ulong __state, ref ulong startRef, NavVector3 start, NavVector3 end, RustNavMeshPath path, bool allowNpcDoors)
        {
            var r = startRef;
            var nav = __instance.debugName;
            ProbeTap.Raw(Fn + "CalculatePath", sb =>
            {
                var f = true;
                Kv(sb, ref f, "nav", nav);
                Kv(sb, ref f, "startRef", __state);
                Kv(sb, ref f, "start", start.Value);
                Kv(sb, ref f, "end", end.Value);
                Kv(sb, ref f, "allowNpcDoors", allowNpcDoors);
                Kv(sb, ref f, "outRef", r);
                Kv(sb, ref f, "corners", Values(path.corners, 0));
                Kv(sb, ref f, "status", Convert.ToInt32(Status.GetValue(path)));
                Kv(sb, ref f, "ret", __result);
            });
        }

        private static void PreDonut(ref ulong startRef, List<NavVector3> resultsNS, out ulong[] __state) =>
            __state = new[] { startRef, (ulong)resultsNS.Count };

        private static void Donut(RustNavmesh __instance, bool __result, ulong[] __state, ref ulong startRef, NavVector3 centerNS, float maxRadius, float minRadius, float angleOffset, int count, List<NavVector3> resultsNS, bool allowNpcDoors)
        {
            var r = startRef;
            var pts = Values(resultsNS, (int)__state[1]);
            var nav = __instance.debugName;
            ProbeTap.Raw(Fn + "FindDonutPointsInCircle", sb =>
            {
                var f = true;
                Kv(sb, ref f, "nav", nav);
                Kv(sb, ref f, "startRef", __state[0]);
                Kv(sb, ref f, "center", centerNS.Value);
                Kv(sb, ref f, "maxRadius", maxRadius);
                Kv(sb, ref f, "minRadius", minRadius);
                Kv(sb, ref f, "angleOffset", angleOffset);
                Kv(sb, ref f, "count", count);
                Kv(sb, ref f, "allowNpcDoors", allowNpcDoors);
                Kv(sb, ref f, "outRef", r);
                Kv(sb, ref f, "points", pts);
                Kv(sb, ref f, "ret", __result);
            });
        }
    }
}
