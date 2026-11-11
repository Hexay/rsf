using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_INVOKEREG=1: every invoke handler QueueAdd/QueueRemove from the start frame, in call
    /// order, to det-invokereg.txt: "f seq a|r handler sender-type owner-net-id method initial repeat
    /// random rand-state thread caller-chain". Pairs two runs' registrations to find the first whose
    /// frame, order or delay differs (research/determinism-spike.md § Stage 2).
    /// </summary>
    internal static class InvokeRegLog
    {
        private static StreamWriter _out;
        private static int _main;
        private static long _seq;

        public static void Arm(Harmony harmony, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_DET_INVOKEREG") != "1") return;
            _main = Thread.CurrentThread.ManagedThreadId;
            _out = new StreamWriter(Path.Combine(dir, "det-invokereg.txt"), false, new UTF8Encoding(false), 1 << 16);
            foreach (var t in new[] { typeof(InvokeHandler), typeof(InvokeHandlerFixedTime), typeof(InvokeHandlerUnscaledTime) })
            {
                harmony.Patch(AccessTools.Method(t.BaseType, "QueueAdd"), prefix: new HarmonyMethod(typeof(InvokeRegLog), nameof(Add)));
                harmony.Patch(AccessTools.Method(t.BaseType, "QueueRemove"), prefix: new HarmonyMethod(typeof(InvokeRegLog), nameof(Remove)));
            }
        }

        private static void Add(object __instance, InvokeAction invoke) => Write('a', __instance, invoke);
        private static void Remove(object __instance, InvokeAction invoke) => Write('r', __instance, invoke);

        private static void Write(char kind, object handler, InvokeAction a)
        {
            if (_out == null || DetClock.StartFrame < 0) return;
            var main = Thread.CurrentThread.ManagedThreadId == _main;
            var sb = new StringBuilder(256).Append(Time.frameCount - DetClock.StartFrame).Append(' ').Append(_seq++)
                .Append(' ').Append(kind).Append(' ').Append(handler.GetType().Name).Append(' ');
            ulong id = 0;
            string sender = "null";
            if (main && a.sender != null)
            {
                sender = a.sender.GetType().Name;
                var owner = a.sender as BaseNetworkable ?? a.sender.GetComponentInParent<BaseNetworkable>();
                if (owner != null && owner.net != null) id = owner.net.ID.Value;
            }
            sb.Append(sender).Append(' ').Append(id).Append(' ')
                .Append(a.action?.Method.DeclaringType?.Name).Append('.').Append(a.action?.Method.Name).Append(' ')
                .Append(a.initial.ToString("R")).Append(' ').Append(a.repeat.ToString("R")).Append(' ').Append(a.random.ToString("R"))
                .Append(' ').Append(main ? RandTap.Ints(Random.state).Replace(" ", "") : "-").Append(' ').Append(main ? "main" : "T" + Thread.CurrentThread.ManagedThreadId)
                .Append(' ').Append(kind == 'a' ? Callers() : "-");
            lock (_out) _out.WriteLine(sb.ToString());
        }

        /// The first non-invoke frames above the registration: who registered it.
        private static string Callers()
        {
            var st = new StackTrace(3, false);
            var sb = new StringBuilder();
            var n = 0;
            for (var i = 0; i < st.FrameCount && n < 4; i++)
            {
                var m = st.GetFrame(i).GetMethod();
                var t = m?.DeclaringType?.Name ?? "?";
                // the Harmony replacement's name spells its generic base with spaces
                if (t.StartsWith("InvokeHandler") || (m?.Name ?? "").Contains("InvokeHandler") || t == "FacepunchBehaviour" || t == "InvokeRegLog") continue;
                if (n++ > 0) sb.Append('<');
                sb.Append(t).Append('.').Append(m?.Name);
            }
            return sb.ToString();
        }

        public static void Close()
        {
            _out?.Dispose();
            _out = null;
        }
    }
}
