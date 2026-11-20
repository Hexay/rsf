using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Reflection;
using System.IO;
using System.Text;
using System.Threading;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_INVOKEREG=1: every invoke handler QueueAdd/QueueRemove from StartServer, in call
    /// order, to det-invokereg.txt: "f seq a|r handler sender-type owner-net-id method initial repeat
    /// random rand-state thread caller-chain t=handler-time", and each ApplyAdds entry as "f seq A
    /// handler sender-type owner-net-id method due", and InvokeOrder's start-frame list as "f seq N
    /// handler key due". `f` is relative to the start frame, or
    /// "@frameCount" before it (det.jsonl `start` = the start frameCount). Pairs two runs'
    /// registrations to find the first whose frame, order or delay differs
    /// (research/determinism-spike.md § Stage 2).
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
                harmony.Patch(AccessTools.Method(t.BaseType, "ApplyAdds"), prefix: new HarmonyMethod(typeof(InvokeRegLog), nameof(Applying)));
            }
        }

        private static string Frame() => DetClock.StartFrame < 0 ? "@" + Time.frameCount : (Time.frameCount - DetClock.StartFrame).ToString();

        private static readonly Dictionary<Type, MethodInfo> GetTimes = new Dictionary<Type, MethodInfo>();

        /// The handler's own clock (`GetTime`: Time.time, fixedTime or the det-rewritten unscaledTime).
        private static float HandlerTime(object handler)
        {
            var t = handler.GetType();
            if (!GetTimes.TryGetValue(t, out var m)) GetTimes[t] = m = AccessTools.Method(t, "GetTime");
            return (float)m.Invoke(handler, null);
        }

        private static void Sender(InvokeAction a, out string sender, out ulong id)
        {
            sender = "null";
            id = 0;
            if (a.sender == null) return;
            sender = a.sender.GetType().Name;
            var owner = a.sender as BaseNetworkable ?? a.sender.GetComponentInParent<BaseNetworkable>();
            if (owner != null && owner.net != null) id = owner.net.ID.Value;
        }

        /// InvokeOrder's start-frame list, canonical order: "f seq N handler key due".
        internal static void Normalized(object handler, IEnumerable<(string key, float due)> items)
        {
            if (_out == null) return;
            var sb = new StringBuilder();
            foreach (var (key, due) in items)
                sb.Append(Frame()).Append(' ').Append(_seq++).Append(" N ").Append(handler.GetType().Name).Append(' ')
                    .Append(key.Replace(' ', '_')).Append(' ').Append(due.ToString("R")).Append('\n');
            lock (_out) _out.Write(sb.ToString());
        }

        /// ApplyAdds' due per pending add: `GetTime() + initial`, what DoTick compares against.
        private static void Applying(object __instance)
        {
            if (_out == null || Thread.CurrentThread.ManagedThreadId != _main) return;
            var list = Traverse.Create(__instance).Field("addList").GetValue();
            var keys = Traverse.Create(list).Property("Values").Property("Buffer").GetValue<InvokeAction[]>();
            var count = Traverse.Create(list).Property("Count").GetValue<int>();
            if (count == 0) return;
            var now = HandlerTime(__instance);
            var name = __instance.GetType().Name;
            var sb = new StringBuilder();
            for (var i = 0; i < count; i++)
            {
                var a = keys[i];
                Sender(a, out var sender, out var id);
                sb.Append(Frame()).Append(' ').Append(_seq++).Append(" A ").Append(name).Append(' ').Append(sender).Append(' ').Append(id).Append(' ')
                    .Append(a.action?.Method.DeclaringType?.Name).Append('.').Append(a.action?.Method.Name).Append(' ')
                    .Append((now + a.initial).ToString("R")).Append('\n');
            }
            lock (_out) _out.Write(sb.ToString());
        }

        private static void Add(object __instance, InvokeAction invoke) => Write('a', __instance, invoke);
        private static void Remove(object __instance, InvokeAction invoke) => Write('r', __instance, invoke);

        private static void Write(char kind, object handler, InvokeAction a)
        {
            if (_out == null) return;
            var main = Thread.CurrentThread.ManagedThreadId == _main;
            var sb = new StringBuilder(256).Append(main ? Frame() : "?").Append(' ').Append(_seq++)
                .Append(' ').Append(kind).Append(' ').Append(handler.GetType().Name).Append(' ');
            ulong id = 0;
            string sender = "null";
            if (main) Sender(a, out sender, out id);
            sb.Append(sender).Append(' ').Append(id).Append(' ')
                .Append(a.action?.Method.DeclaringType?.Name).Append('.').Append(a.action?.Method.Name).Append(' ')
                .Append(a.initial.ToString("R")).Append(' ').Append(a.repeat.ToString("R")).Append(' ').Append(a.random.ToString("R"))
                .Append(' ').Append(main ? RandTap.Ints(Random.state).Replace(" ", "") : "-").Append(' ').Append(main ? "main" : "T" + Thread.CurrentThread.ManagedThreadId)
                .Append(' ').Append(kind == 'a' ? Callers() : "-")
                .Append(" t=").Append(main ? HandlerTime(handler).ToString("R") : "-");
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
