using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DETERMINISM: every ObjectWorkQueue / PersistentObjectWorkQueue run drains its whole queue
    /// (vanilla stops when a Stopwatch budget runs out, so the job count per frame follows wall time).
    /// The runners live on generic classes the DetClock scan skips: one prefix per closed type.
    /// </summary>
    internal static class WorkQueues
    {
        private static readonly (Type def, string method)[] Runners =
        {
            (typeof(ObjectWorkQueue<>), "RunQueue"),
            (typeof(PersistentObjectWorkQueue<>), "RunList"),
            (typeof(PersistentObjectWorkQueueListBacked<>), "RunList"),
        };

        public static void Arm(Harmony harmony)
        {
            var prefix = new HarmonyMethod(typeof(WorkQueues), nameof(Prefix));
            var done = new HashSet<MethodBase>();
            var asm = typeof(BaseEntity).Assembly;
            Type[] types;
            try { types = asm.GetTypes(); }
            catch (ReflectionTypeLoadException ex) { types = ex.Types.Where(t => t != null).ToArray(); }
            foreach (var t in types)
                for (var b = t.BaseType; b != null; b = b.BaseType)
                {
                    if (!b.IsGenericType || b.ContainsGenericParameters) continue;
                    var def = b.GetGenericTypeDefinition();
                    foreach (var (d, name) in Runners)
                    {
                        if (d != def) continue;
                        var m = AccessTools.Method(b, name, new[] { typeof(double) });
                        if (m == null || !done.Add(m)) continue;
                        try { harmony.Patch(m, prefix: prefix); }
                        catch (Exception ex) { Debug.LogWarning($"[rsf-det] {b}.{name} not patched: {ex.Message}"); }
                    }
                }
            // IOEntity.ProcessQueue's budgets: one UpdateOutputs can outlast 0.5 ms, splitting a
            // generator's duplicate queue entries over frames (igniter self-hurts, repro igniter)
            IOEntity.frameBudgetElectricHighPriorityMs = IOEntity.frameBudgetElectricLowPriorityMs = 1e9f;
            IOEntity.frameBudgetFluidMs = IOEntity.frameBudgetKineticMs = 1e9f;
            IOEntity.frameBudgetGenericMs = IOEntity.frameBudgetIndustrialMs = 1e9f;
            Debug.Log($"[rsf-det] work queues: {done.Count} runners unbudgeted, IO queues too");
        }

        private static void Prefix(ref double maximumMilliseconds) => maximumMilliseconds = 1e9;
    }
}
