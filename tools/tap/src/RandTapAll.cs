using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using Debug = UnityEngine.Debug;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_RAND_SITES=* (det recordings): RandTap's state-around-call record on every game method
    /// that calls UnityEngine.Random directly (RandCensus's scan), from boot, so any draw site ours ports
    /// has vanilla calls to pin. A site's record spans its own call as a curated one's does; a caller that
    /// draws only through a helper (Vector3Ex.Range, ListEx.GetRandom) is attributed to that helper.
    /// </summary>
    internal static class RandTapAll
    {
        public const string Wildcard = "*";

        public static void Arm(Harmony harmony, HarmonyMethod prefix, HarmonyMethod finalizer, HashSet<MethodBase> done)
        {
            int patched = 0, failed = 0;
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies().Where(RandCensus.Game))
                foreach (var m in IlScan.Callers(asm, t => t.DeclaringType == typeof(Random) && t.Name != "get_state" && t.Name != "set_state"))
                {
                    if (!done.Add(m)) continue;
                    try { harmony.Patch(m, prefix: prefix, finalizer: finalizer); patched++; }
                    catch { failed++; }
                }
            Debug.Log($"[rsf-tap] rand *: {patched} callers patched ({failed} failed)");
        }
    }
}
