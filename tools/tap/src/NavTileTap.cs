using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using HarmonyLib;
using Rust.Ai.Gen2.Nav;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// What changes a navmesh after the det start frame's `start.navmesh` save (`RSF_TAP_NAV=1`): tile
    /// adds (the tile bytes, copied before native takes ownership), tile removals and door poly-flag
    /// writes, in the probe stream's seq order, so rsf-nav's oracle replays the query-time navmesh.
    /// </summary>
    internal static class NavTileTap
    {
        public static void Patch(Harmony h)
        {
            var t = typeof(RustNavmesh);
            HarmonyMethod M(string n) => new HarmonyMethod(typeof(NavTileTap), n);
            h.Patch(AccessTools.Method(t, nameof(RustNavmesh.AddTile)), prefix: M(nameof(Add)));
            h.Patch(AccessTools.Method(t, nameof(RustNavmesh.FailTile)), prefix: M(nameof(Fail)));
            h.Patch(AccessTools.Method(t, nameof(RustNavmesh.SetDoorPolyFlagsForRefs)), postfix: M(nameof(ForRefs)));
            h.Patch(AccessTools.Method(t, nameof(RustNavmesh.SetDoorPolyFlags)), postfix: M(nameof(InObb)));
        }

        public static void SaveStart(string dir)
        {
            var nm = RustNavigation.Instance?.DefaultNavmesh;
            if (nm == null) return;
            var ok = nm.Save(Path.Combine(dir, "start.navmesh"));
            ProbeTap.Raw(NavTap.Fn + "Save", sb =>
            {
                var f = true;
                NavTap.Kv(sb, ref f, "nav", nm.debugName);
                NavTap.Kv(sb, ref f, "file", "start.navmesh");
                NavTap.Kv(sb, ref f, "ret", ok);
            });
            Debug.Log("[rsf-tap] nav: start.navmesh saved " + ok);
        }

        private static void Add(RustNavmesh __instance, int tx, int ty, IntPtr tileData, int dataSize)
        {
            if (tileData == IntPtr.Zero || dataSize <= 0) return;
            var b = new byte[dataSize];
            Marshal.Copy(tileData, b, 0, dataSize);
            var nav = __instance.debugName;
            ProbeTap.Raw(NavTap.Fn + "AddTile", sb =>
            {
                var f = true;
                NavTap.Kv(sb, ref f, "nav", nav);
                NavTap.Kv(sb, ref f, "tx", tx);
                NavTap.Kv(sb, ref f, "ty", ty);
                NavTap.Kv(sb, ref f, "data", Convert.ToBase64String(b));
            });
        }

        private static void Fail(RustNavmesh __instance, int tx, int ty)
        {
            var nav = __instance.debugName;
            ProbeTap.Raw(NavTap.Fn + "FailTile", sb =>
            {
                var f = true;
                NavTap.Kv(sb, ref f, "nav", nav);
                NavTap.Kv(sb, ref f, "tx", tx);
                NavTap.Kv(sb, ref f, "ty", ty);
            });
        }

        private static void ForRefs(RustNavmesh __instance, bool __result, ulong[] refs, int refCount, DoorPolyState state)
        {
            if (!__result || refs == null || refCount <= 0) return;
            var r = refs.Take(refCount).ToArray();
            var nav = __instance.debugName;
            ProbeTap.Raw(NavTap.Fn + "SetDoorPolyFlagsForRefs", sb =>
            {
                var f = true;
                NavTap.Kv(sb, ref f, "nav", nav);
                NavTap.Kv(sb, ref f, "refs", r);
                NavTap.Kv(sb, ref f, "state", Convert.ToInt32(state));
            });
        }

        // outRefCount stays -1 when native was never called
        private static void InObb(RustNavmesh __instance, NavVector3 center, Vector3 halfExtents, Vector2 axisXZ, DoorPolyState state, int area,
            NavVector3 ownerPos, Vector3[] groupOwnerPositions, int groupOwnerCount, int maxOutRefs, ref int outRefCount)
        {
            if (outRefCount < 0) return;
            var owners = groupOwnerPositions == null ? Array.Empty<Vector3>() : groupOwnerPositions.Take(Math.Max(0, groupOwnerCount)).ToArray();
            var (nav, n) = (__instance.debugName, outRefCount);
            ProbeTap.Raw(NavTap.Fn + "SetDoorPolyFlags", sb =>
            {
                var f = true;
                NavTap.Kv(sb, ref f, "nav", nav);
                NavTap.Kv(sb, ref f, "center", center.Value);
                NavTap.Kv(sb, ref f, "halfExtents", halfExtents);
                NavTap.Kv(sb, ref f, "axis", axisXZ);
                NavTap.Kv(sb, ref f, "state", Convert.ToInt32(state));
                NavTap.Kv(sb, ref f, "area", area);
                NavTap.Kv(sb, ref f, "ownerPos", ownerPos.Value);
                NavTap.Kv(sb, ref f, "owners", owners);
                NavTap.Kv(sb, ref f, "maxOutRefs", maxOutRefs);
                NavTap.Kv(sb, ref f, "outRefCount", n);
            });
        }
    }
}
