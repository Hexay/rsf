using System;
using System.Collections;
using System.IO;
using System.Reflection;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_INVOKES=&lt;from&gt;-&lt;to&gt; (frames since start): before each invoke handler's DoTick in
    /// that range, the invokes due, in run order, to det-invokes.txt: "f handler index time method target-type net-id repeat random sender-where".
    /// Names the invoke whose due frame differs between two runs (research/determinism-spike.md).
    /// </summary>
    internal static class InvokeLog
    {
        private static StreamWriter _out;
        private static int _from, _to;

        public static void Arm(Harmony harmony, string dir)
        {
            var range = Environment.GetEnvironmentVariable("RSF_DET_INVOKES");
            if (string.IsNullOrEmpty(range)) return;
            var parts = range.Split('-');
            _from = int.Parse(parts[0]);
            _to = int.Parse(parts[1]);
            _out = new StreamWriter(Path.Combine(dir, "det-invokes.txt"), false, new UTF8Encoding(false), 1 << 16);
            foreach (var t in new[] { typeof(InvokeHandler), typeof(InvokeHandlerFixedTime), typeof(InvokeHandlerUnscaledTime) })
                harmony.Patch(AccessTools.Method(t.BaseType, "DoTick"), prefix: new HarmonyMethod(typeof(InvokeLog), nameof(Prefix)));
        }

        private static void Prefix(object __instance)
        {
            if (_out == null || DetClock.StartFrame < 0) return;
            var f = Time.frameCount - DetClock.StartFrame;
            if (f < _from || f > _to) return;
            var type = __instance.GetType();
            var list = AccessTools.Field(type.BaseType, "curList").GetValue(__instance);
            var keys = InvokeOrder.Buffer(AccessTools.Property(list.GetType(), "Keys").GetValue(list));
            var values = InvokeOrder.Buffer(AccessTools.Property(list.GetType(), "Values").GetValue(list));
            var count = (int)AccessTools.Property(list.GetType(), "Count").GetValue(list);
            var now = (float)AccessTools.Method(type, "GetTime").Invoke(__instance, null);
            for (var i = 0; i < count; i++)
            {
                // the first frame of the range lists everything pending, with its index
                if (now < (float)values[i] && f != _from) continue;
                var action = (Delegate)AccessTools.Field(keys[i].GetType(), "action").GetValue(keys[i]);
                var target = action?.Target;
                // a brain's invokes (TickMovement) name its NPC: by place alone a spawn-frame run has no owner
                var owner = target is BaseAIBrain b ? b.GetBaseEntity() : target as BaseNetworkable;
                var id = owner != null && owner.net != null ? owner.net.ID.Value : 0;
                var kt = keys[i].GetType();
                var repeat = (float)AccessTools.Field(kt, "repeat").GetValue(keys[i]);
                var random = (float)AccessTools.Field(kt, "random").GetValue(keys[i]);
                var sender = AccessTools.Field(kt, "sender").GetValue(keys[i]) as Component;
                var where = sender != null ? InvokeOrder.Where(sender) : "-";
                _out.WriteLine($"{f} {type.Name} {i} {((float)values[i]).ToString("R")} {action?.Method.DeclaringType?.Name}.{action?.Method.Name} {target?.GetType().Name} {id} {repeat.ToString("R")} {random.ToString("R")} {where}");
            }
            if (f == _to) _out.Flush();
        }

        public static void Close()
        {
            _out?.Dispose();
            _out = null;
        }
    }
}
