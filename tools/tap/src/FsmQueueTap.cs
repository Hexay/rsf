using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using HarmonyLib;
using Rust.Ai.Gen2;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// The Gen2 FSM work queues (FSMComponent.defaultWorkQueue, CritterAnimalFSM.critterWorkQueue):
    /// RunList stops on a wall-clock budget (ai.fsm_frametime 1 ms, ai.critters_frametime 0.2 ms),
    /// so a costly tick (a wake) pushes the FSMs after it to the next frame. A frame whose run left
    /// queued FSMs untouched writes {"t","tt","clock":"fsm_skip","ids":[their net ids]}
    /// (rsf_server animal::brain::queue).
    /// </summary>
    internal static class FsmQueueTap
    {
        private static FieldInfo _workList;
        private static readonly HashSet<FSMComponent> Ran = new HashSet<FSMComponent>();
        private static bool _on;

        public static void Arm(Harmony harmony)
        {
            var list = typeof(PersistentObjectWorkQueue<FSMComponent>);
            _workList = AccessTools.Field(list, "workList");
            var run = AccessTools.Method(list, "RunList", new[] { typeof(double) });
            var job = AccessTools.Method(typeof(FSMComponent.TickFSMWorkQueue), "RunJob");
            if (_workList == null || run == null || job == null) { Debug.LogWarning("[rsf-tap] fsm queue sites missing"); return; }
            harmony.Patch(run, prefix: new HarmonyMethod(typeof(FsmQueueTap), nameof(RunPrefix)),
                finalizer: new HarmonyMethod(typeof(FsmQueueTap), nameof(RunFinalizer)));
            harmony.Patch(job, prefix: new HarmonyMethod(typeof(FsmQueueTap), nameof(JobPrefix)));
        }

        private static void RunPrefix(object __instance)
        {
            _on = RandTap.OnMain && __instance is FSMComponent.TickFSMWorkQueue;
            Ran.Clear();
        }

        private static void JobPrefix(FSMComponent component)
        {
            if (_on) Ran.Add(component);
        }

        private static Exception RunFinalizer(Exception __exception, object __instance)
        {
            if (!_on) return __exception;
            _on = false;
            var skipped = new List<ulong>();
            if (_workList.GetValue(__instance) is IEnumerable all)
                foreach (var o in all)
                    if (o is FSMComponent f && !Ran.Contains(f) && f.GetBaseEntity()?.net != null) skipped.Add(f.GetBaseEntity().net.ID.Value);
            Ran.Clear();
            if (skipped.Count == 0) return __exception;
            var sb = new System.Text.StringBuilder(64 + 8 * skipped.Count).Append(ClockTap.Head()).Append(",\"clock\":\"fsm_skip\",\"ids\":[")
                .Append(string.Join(",", skipped.Select(i => i.ToString(CultureInfo.InvariantCulture)))).Append(']');
            ClockTap.End(sb);
            return __exception;
        }
    }
}
