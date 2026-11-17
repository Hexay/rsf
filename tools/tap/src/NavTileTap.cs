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
            h.Patch(AccessTools.Method(typeof(RustNavigation), nameof(RustNavigation.RebuildTilesUnder)), prefix: M(nameof(Under)));
            if (GeoDir != null)
                h.Patch(AccessTools.Method(typeof(BackgroundTileBuilder), "DoWorkFromBackgroundThread"), prefix: M(nameof(Geo)));
        }

        /// `RSF_TAP_NAVGEO=<dir>`: every tile build's Recast input (`DumpTileGeometry`, v3) to
        /// `<dir>/f<detframe>_<tx>_<ty>_<seq>.geo`; det captures build synchronously, so the frame is the request's.
        private static readonly string GeoDir = Environment.GetEnvironmentVariable("RSF_TAP_NAVGEO");
        private static int _geoSeq;

        private static void Geo(object[] __args)
        {
            if (DetClock.StartFrame < 0) return;
            var f = Time.frameCount - DetClock.StartFrame;
            var req = __args[0];
            var tx = (int)AccessTools.Field(req.GetType(), "tx").GetValue(req);
            var ty = (int)AccessTools.Field(req.GetType(), "ty").GetValue(req);
            Directory.CreateDirectory(GeoDir);
            BackgroundTileBuilder.DumpGeometryRequest = (tx, ty, Path.Combine(GeoDir, $"f{f}_{tx}_{ty}_{_geoSeq++}.geo"));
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

        /// `RebuildTilesUnder`'s inputs: the entity pose, `WorldSpaceBounds` and each collider's `bounds`.
        private static void Under(BaseEntity entity)
        {
            var wb = entity.WorldSpaceBounds().ToBounds();
            var tr = entity.transform;
            var cols = entity.GetComponentsInChildren<Collider>();
            ProbeTap.Raw("Rust.Ai.Gen2.Nav.RustNavigation.RebuildTilesUnder", sb =>
            {
                var f = true;
                NavTap.Kv(sb, ref f, "ent", entity.net?.ID.Value ?? 0);
                NavTap.Kv(sb, ref f, "pos", tr.position);
                NavTap.Kv(sb, ref f, "rot", tr.rotation);
                NavTap.Kv(sb, ref f, "wmin", wb.min);
                NavTap.Kv(sb, ref f, "wmax", wb.max);
                for (var i = 0; i < cols.Length; i++)
                {
                    var c = cols[i];
                    var tag = $"{c.GetType().Name}/{c.gameObject.layer}/{(c.enabled ? 1 : 0)}{(c.isTrigger ? 1 : 0)}";
                    NavTap.Kv(sb, ref f, $"c{i}", tag);
                    NavTap.Kv(sb, ref f, $"c{i}min", c.bounds.min);
                    NavTap.Kv(sb, ref f, $"c{i}max", c.bounds.max);
                }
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
