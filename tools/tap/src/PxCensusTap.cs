using System;
using System.IO;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_PXCENSUS=1: once the server opens its connection (boot and save load done), every enabled
    /// collider and Rigidbody counted per owner type and layer, with its RigidSim ID range, plus the ID pool
    /// (`census`/`pool` lines of tools/truth/src/PxIds.cs), into pxcensus.txt. Ours' boot actor count is
    /// compared against it (docs/server/PHYSX.md).
    /// </summary>
    internal static class PxCensusTap
    {
        private static string _path;

        public static void Arm(Harmony harmony, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_PXCENSUS") != "1") return;
            _path = Path.Combine(dir, "pxcensus.txt");
            harmony.Patch(AccessTools.Method(typeof(ServerMgr), nameof(ServerMgr.OpenConnection)),
                postfix: new HarmonyMethod(typeof(PxCensusTap), nameof(OpenPostfix)));
        }

        private static void OpenPostfix()
        {
            try
            {
                var sb = new StringBuilder(1 << 16);
                PxIds.Census(sb, layers: true);
                PxIds.Pool(sb);
                sb.Append('\n');
                PxOrderTap.Append(sb);
                File.WriteAllText(_path, sb.ToString());
                Debug.Log("[rsf-tap] pxcensus -> " + _path);
                PxOrderTruth.Write(Path.GetDirectoryName(_path));
            }
            catch (Exception ex) { Debug.LogError("[rsf-tap] pxcensus failed: " + ex); }
        }
    }
}
