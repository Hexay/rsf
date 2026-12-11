using System;
using System.IO;
using HarmonyLib;
using Rust.Ai.Gen2.Nav;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DETERMINISM's RustNav (Gen2) navmesh: every build is synchronous (background tile builds
    /// land at wall-clock frames). DetNavDefer makes the synchronous builds cheaper without changing
    /// what they produce. See research/determinism-spike.md.
    /// </summary>
    internal static class DetNav
    {
        public static void Arm(Harmony h)
        {
            var sync = new HarmonyMethod(typeof(DetNav), nameof(SyncPrefix));
            foreach (var m in new[] { "RebuildDefaultNavmesh", "Load", "RebuildTilesInBounds" })
                h.Patch(AccessTools.Method(typeof(RustNavigation), m), prefix: sync);
            if (Environment.GetEnvironmentVariable("RSF_DET_NAVDEFER") != "0") DetNavDefer.Arm(h);
        }

        private static void SyncPrefix(ref bool synchronous) => synchronous = true;

        /// RSF_DET_NAVCACHE=save: the start frame's default navmesh to boot.navmesh, which tap-run.sh
        /// keeps beside the save for later boots to load instead of building.
        public static void SaveCache(string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_DET_NAVCACHE") != "save") return;
            var nm = RustNavigation.Instance?.DefaultNavmesh;
            // ai.move false holds BootstrapBuildNavMesh's WaitUntil: no navmesh, which det-record records
            if (nm == null) { Debug.Log("[rsf-det] boot.navmesh none"); return; }
            var ok = nm.Save(Path.Combine(dir, "boot.navmesh"));
            Debug.Log("[rsf-det] boot.navmesh saved " + ok);
        }
    }
}
