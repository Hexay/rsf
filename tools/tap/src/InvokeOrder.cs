using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_NORMALIZE=1, at the server-start frame: every invoke handler's list is rebuilt in a
    /// fixed order (sender net id, sender type, method) with fixed due times: a repeating invoke at
    /// now + phase × repeat, phase = FNV(net id, method) / 2^32; a one-shot at now + its initial
    /// delay. Boot registers invokes in an order and at times that follow loading (2 runs: first
    /// DoTick jitter parting at frame 10), so without this the jitter draws part within seconds.
    /// A rule ours can apply to its own invokes (research/determinism-spike.md).
    /// </summary>
    internal static class InvokeOrder
    {
        public static void Apply()
        {
            if (Environment.GetEnvironmentVariable("RSF_DET_NORMALIZE") != "1") return;
            var total = 0;
            foreach (var t in new[] { typeof(InvokeHandler), typeof(InvokeHandlerFixedTime), typeof(InvokeHandlerUnscaledTime) })
                foreach (var h in UnityEngine.Object.FindObjectsOfType(t))
                    total += Rebuild(h);
            Debug.Log($"[rsf-det] invokes normalized: {total}");
        }

        private static int Rebuild(object handler)
        {
            var type = handler.GetType();
            var list = AccessTools.Field(type.BaseType, "curList").GetValue(handler);
            var lt = list.GetType();
            var keys = Buffer(AccessTools.Property(lt, "Keys").GetValue(list));
            var count = (int)AccessTools.Property(lt, "Count").GetValue(list);
            var now = (float)AccessTools.Method(type, "GetTime").Invoke(handler, null);
            // boot's registrations still wait in addList (ApplyAdds runs in the handler's Update)
            var pending = AccessTools.Field(type.BaseType, "addList").GetValue(handler);
            var pt = pending.GetType();
            var adds = Buffer(AccessTools.Property(pt, "Values").GetValue(pending));
            var addCount = (int)AccessTools.Property(pt, "Count").GetValue(pending);
            var all = Enumerable.Range(0, count).Select(i => keys[i]).Concat(Enumerable.Range(0, addCount).Select(i => adds[i])).Distinct().ToList();
            AccessTools.Method(pt, "Clear").Invoke(pending, null);
            var items = new List<(InvokeAction a, ulong id, string sender, string method)>();
            foreach (var o in all)
            {
                var a = (InvokeAction)o;
                // brains and other components: their entity's id
                var owner = a.sender == null ? null : a.sender as BaseNetworkable ?? a.sender.GetComponentInParent<BaseNetworkable>();
                var id = owner != null && owner.net != null ? owner.net.ID.Value : 0;
                items.Add((a, id, a.sender == null ? "" : a.sender.GetType().Name,
                    a.action?.Method.DeclaringType?.Name + "." + a.action?.Method.Name));
            }
            var sorted = items.OrderBy(x => x.id).ThenBy(x => x.sender, StringComparer.Ordinal)
                .ThenBy(x => x.method, StringComparer.Ordinal).ToList();
            AccessTools.Method(lt, "Clear").Invoke(list, null);
            var add = AccessTools.Method(lt, "Add");
            foreach (var x in sorted)
            {
                var due = x.a.repeat > 0f ? now + Phase(x.id, x.method) * x.a.repeat : now + x.a.initial;
                add.Invoke(list, new object[] { x.a, due });
            }
            return sorted.Count;
        }

        private static float Phase(ulong id, string method)
        {
            var h = 2166136261u;
            foreach (var c in id.ToString() + "/" + method) h = (h ^ c) * 16777619u;
            return h / 4294967296f;
        }

        /// A Facepunch BufferList's backing array.
        internal static IList Buffer(object bufferList)
        {
            var t = bufferList.GetType();
            var f = AccessTools.Field(t, "Buffer");
            return (IList)(f != null ? f.GetValue(bufferList) : AccessTools.Property(t, "Buffer").GetValue(bufferList));
        }
    }
}
