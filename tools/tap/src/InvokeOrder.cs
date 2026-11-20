using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// On in RSF_DETERMINISM mode (RSF_DET_NORMALIZE=0: off): before each invoke handler's first DoTick from the start frame, its list
    /// (boot's registrations, applied) is put in a canonical order: sender type, method, sender path
    /// and position, owner net id. Boot registers in load order, which follows async asset loads,
    /// and draws random initial delays in that order: every repeating invoke is due at
    /// now + Phase(key) × repeat instead (rsf-server's lockstep computes the same); one-shots keep
    /// their due; the dead-sender sweep restarts at 0. See
    /// research/determinism-spike.md § Stage 2.
    /// </summary>
    internal static class InvokeOrder
    {
        private static readonly HashSet<Type> Done = new HashSet<Type>();
        internal static int Normalized, Reassigned;
        internal static bool Enabled;

        public static void Arm(Harmony harmony)
        {
            if (Environment.GetEnvironmentVariable("RSF_DET_NORMALIZE") == "0") return;
            Enabled = true;
            var prefix = new HarmonyMethod(typeof(InvokeOrder), nameof(Prefix)) { priority = Priority.First };
            foreach (var t in new[] { typeof(InvokeHandler), typeof(InvokeHandlerFixedTime), typeof(InvokeHandlerUnscaledTime) })
                harmony.Patch(AccessTools.Method(t.BaseType, "DoTick"), prefix: prefix);
        }

        private static void Prefix(object __instance)
        {
            if (DetClock.StartFrame < 0 || !Done.Add(__instance.GetType())) return;
            var list = (ListDictionary<InvokeAction, float>)AccessTools.Field(__instance.GetType().BaseType, "curList").GetValue(__instance);
            var now = (float)AccessTools.Method(__instance.GetType(), "GetTime").Invoke(__instance, null);
            var items = new List<(InvokeAction a, float due, ulong id, string key)>();
            for (var i = 0; i < list.Count; i++)
            {
                var a = list.Keys[i];
                var owner = a.sender == null ? null : a.sender as BaseNetworkable ?? a.sender.GetComponentInParent<BaseNetworkable>();
                var id = owner != null && owner.net != null ? owner.net.ID.Value : 0;
                var method = a.action?.Method.DeclaringType?.Name + "." + a.action?.Method.Name;
                var type = a.sender == null ? "" : a.sender.GetType().Name;
                // net id last: entities boot spawns (monument sirens, radiation) get ids in load order
                // a vehicle settles during boot: its saved id, not its position
                var place = owner is BaseVehicle && id != 0 ? $"#{id}" : Where(a.sender);
                var site = $"{type}/{method}/{place}";
                var key = $"{site}/{id:D20}";
                var due = list.Values[i];
                // a repeating invoke's phase is boot timing (often a boot-stream draw): a hash
                // instead, without the id (boot-spawned entities get theirs in load order)
                if (a.repeat > 0f && !float.IsNaN(due))
                {
                    due = now + Phase(site) * a.repeat;
                    Reassigned++;
                }
                items.Add((a, due, id, key));
            }
            var sorted = items.OrderBy(x => x.key, StringComparer.Ordinal).ToList();
            list.Clear();
            foreach (var x in sorted) list.Add(x.a, x.due);
            InvokeRegLog.Normalized(__instance, sorted.Select(x => (x.key, x.due)));
            // RemoveExpired's 50-per-frame dead-sender sweep resumes where boot's last frame left it
            AccessTools.Field(__instance.GetType().BaseType, "nullIndex").SetValue(__instance, 0);
            Normalized += sorted.Count;
            Debug.Log($"[rsf-det] {__instance.GetType().Name}: {sorted.Count} invokes normalized, {Reassigned} dues reassigned");
        }

        /// Hierarchy path and position bits: stable across runs for unnetworked scene objects.
        internal static string Where(Component c)
        {
            if (c == null) return "";
            var sb = new StringBuilder();
            for (var t = c.transform; t != null; t = t.parent) sb.Insert(0, "/" + t.name);
            var p = c.transform.position;
            return sb.Append('@').Append(Bits(p.x)).Append(',').Append(Bits(p.y)).Append(',').Append(Bits(p.z)).ToString();
        }

        internal static float Phase(string key)
        {
            var h = 2166136261u;
            foreach (var c in key) h = (h ^ c) * 16777619u;
            return h / 4294967296f;
        }

        private static string Bits(float v) => BitConverter.SingleToInt32Bits(v).ToString("x8");

        /// A Facepunch BufferList's backing array.
        internal static IList Buffer(object bufferList)
        {
            var t = bufferList.GetType();
            var f = AccessTools.Field(t, "Buffer");
            return (IList)(f != null ? f.GetValue(bufferList) : AccessTools.Property(t, "Buffer").GetValue(bufferList));
        }
    }
}
