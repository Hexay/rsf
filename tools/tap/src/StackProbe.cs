using System;
using System.IO;
using System.Text;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_STACK=&lt;from&gt;-&lt;to&gt; (det frames): every BaseNetworkable.Spawn in that range, with
    /// its managed call stack, to det-stack.txt: "f net-id type prefab | caller &lt; caller …". Names
    /// who spawns an unexplained burst (the first 256 spawns).
    /// </summary>
    internal static class StackProbe
    {
        private static StreamWriter _out;
        private static int _from, _to, _left = 256;

        public static void Arm(Harmony harmony, string dir)
        {
            var env = Environment.GetEnvironmentVariable("RSF_DET_STACK");
            if (string.IsNullOrEmpty(env)) return;
            var parts = env.Split('-');
            _from = int.Parse(parts[0]);
            _to = parts.Length > 1 ? int.Parse(parts[1]) : _from;
            _out = new StreamWriter(Path.Combine(dir, "det-stack.txt"), false, new UTF8Encoding(false)) { AutoFlush = true };
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)),
                postfix: new HarmonyMethod(typeof(StackProbe), nameof(Postfix)));
        }

        private static void Postfix(BaseNetworkable __instance)
        {
            if (_out == null || DetClock.StartFrame < 0 || _left <= 0) return;
            var f = Time.frameCount - DetClock.StartFrame;
            if (f < _from || f > _to) return;
            _left--;
            var trace = new System.Diagnostics.StackTrace(2, false);
            var sb = new StringBuilder();
            sb.Append(f).Append(' ').Append(__instance.net?.ID.Value ?? 0).Append(' ').Append(__instance.GetType().Name)
                .Append(' ').Append(__instance.PrefabName).Append(" |");
            for (var i = 0; i < Math.Min(trace.FrameCount, 24); i++)
            {
                var m = trace.GetFrame(i).GetMethod();
                sb.Append(i == 0 ? " " : " < ").Append(m?.DeclaringType?.Name).Append('.').Append(m?.Name);
            }
            _out.WriteLine(sb.ToString());
        }
    }
}
