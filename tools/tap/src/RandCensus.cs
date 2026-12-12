using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DET_RANDLOG=1: every method of the game assemblies that calls UnityEngine.Random gets
    /// RandTap's state-around-call record, to det-rand.jsonl, from the server-start frame:
    /// {"f","site","s0","s1"[,"ent"]} per main-thread call that drew (a nested caller logs after its callee);
    /// draws between records that no patched method owns come out as "unlogged before:&lt;method&gt;"
    /// or "unlogged phase:&lt;player-loop phase&gt;".
    /// Names the draw site where two runs' Random states part (research/determinism-spike.md).
    /// </summary>
    internal static class RandCensus
    {
        private static StreamWriter _out;
        private static int _main;
        private static long _lines;
        private const long MaxLines = 4_000_000;

        public static void Arm(Harmony harmony, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_DET_RANDLOG") != "1") return;
            _main = Thread.CurrentThread.ManagedThreadId;
            _out = new StreamWriter(Path.Combine(dir, "det-rand.jsonl"), false, new UTF8Encoding(false), 1 << 16);
            var prefix = new HarmonyMethod(typeof(RandCensus), nameof(Prefix));
            var finalizer = new HarmonyMethod(typeof(RandCensus), nameof(Finalizer));
            int patched = 0, failed = 0;
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies().Where(Game))
                foreach (var m in IlScan.Callers(asm, t => t.DeclaringType == typeof(Random) && t.Name != "get_state" && t.Name != "set_state"))
                {
                    try { harmony.Patch(m, prefix: prefix, finalizer: finalizer); patched++; }
                    catch { failed++; }
                }
            // Unity messages too: a message that logs with no logged callee inside drew through
            // something the scan can't see (generic helpers, native callbacks)
            var messages = new[] { "Update", "FixedUpdate", "LateUpdate", "OnTriggerEnter", "OnTriggerExit", "OnTriggerStay", "OnCollisionEnter", "OnCollisionExit", "OnCollisionStay" };
            int msgs = 0;
            const BindingFlags all = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.DeclaredOnly;
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies().Where(Game))
            {
                Type[] types;
                try { types = asm.GetTypes(); }
                catch (ReflectionTypeLoadException ex) { types = ex.Types.Where(t => t != null).ToArray(); }
                foreach (var t in types.Where(t => typeof(MonoBehaviour).IsAssignableFrom(t) && !t.ContainsGenericParameters))
                {
                    // the invoke handlers' DoTick sits on their generic base: its draws are the invokes' random repeat jitter
                    var tick = t.BaseType != null && t.BaseType.IsGenericType ? AccessTools.Method(t.BaseType, "DoTick") : null;
                    foreach (var m in t.GetMethods(all).Where(m => messages.Contains(m.Name) && !m.IsAbstract && m.GetMethodBody() != null)
                        .Concat(tick == null ? Enumerable.Empty<MethodInfo>() : new[] { tick }))
                    {
                        try { harmony.Patch(m, prefix: prefix, finalizer: finalizer); msgs++; }
                        catch { failed++; }
                    }
                }
            }
            // draws only through a generic helper (ListEx.GetRandom<T>), which the scan can't patch
            foreach (var m in new[] { AccessTools.Method(typeof(DeepSeaManager), nameof(DeepSeaManager.GeneratePortalDirections)) })
            {
                try { harmony.Patch(m, prefix: prefix, finalizer: finalizer); patched++; }
                catch { failed++; }
            }
            ArmPhases();
            Debug.Log($"[rsf-det] rand census: {patched} callers, {msgs} messages ({failed} failed)");
        }

        internal static bool Game(Assembly a)
        {
            var n = a.GetName().Name;
            return n == "Assembly-CSharp" || n == "Assembly-CSharp-firstpass" || n.StartsWith("Rust.") || n.StartsWith("Facepunch.");
        }

        private static Random.State _last;
        private static int _depth;

        private static void Prefix(out Random.State __state, MethodBase __originalMethod)
        {
            __state = default;
            if (Thread.CurrentThread.ManagedThreadId != _main) return;
            __state = Random.state;
            if (_depth++ == 0) Unlogged("before:" + Name(__originalMethod), __state);
        }

        private static Exception Finalizer(Exception __exception, Random.State __state, MethodBase __originalMethod, object __instance)
        {
            if (Thread.CurrentThread.ManagedThreadId != _main) return __exception;
            _depth--;
            var s1 = Random.state;
            if (!s1.Equals(__state)) Write(Name(__originalMethod), __state, s1, AiOwner(__instance));
            return __exception;
        }

        /// "ent": the NPC a Gen1 brain part draws for (rsf-server's census picks its own NPC's draw, rand/shared.rs).
        private static ulong AiOwner(object o) =>
            o is BaseAIEvent || o is BaseAIBrain || o is BaseAIBrain.BasicAIState || o is AIBrainSenses || o is BaseNavigator
                ? ProbeTargets.OwnerOf(o)?.net?.ID.Value ?? 0 : 0;

        /// A draw nothing logged since the last record: written as "unlogged <where>".
        private static void Unlogged(string where, Random.State now)
        {
            if (!now.Equals(_last)) Write("unlogged " + where, _last, now);
        }

        private static string Name(MethodBase m) => m.DeclaringType?.Name + "." + m.Name;

        private static void Write(string site, Random.State s0, Random.State s1, ulong ent = 0)
        {
            _last = s1;
            if (_out == null || DetClock.StartFrame < 0 || _lines++ >= MaxLines) return;
            _out.Write(new StringBuilder(160).Append("{\"f\":").Append(Time.frameCount - DetClock.StartFrame)
                .Append(",\"site\":\"").Append(site).Append("\",\"s0\":").Append(RandTap.Ints(s0))
                .Append(",\"s1\":").Append(RandTap.Ints(s1))
                .Append(ent != 0 ? ",\"ent\":" + ent.ToString(System.Globalization.CultureInfo.InvariantCulture) : "").Append("}\n").ToString());
        }

        /// A mark at the start of each top-level player-loop phase (EarlyUpdate, FixedUpdate, …).
        private static void ArmPhases()
        {
            var loop = UnityEngine.LowLevel.PlayerLoop.GetCurrentPlayerLoop();
            var subs = loop.subSystemList;
            for (var i = 0; i < subs.Length; i++)
            {
                var name = subs[i].type?.Name ?? i.ToString();
                var mark = new UnityEngine.LowLevel.PlayerLoopSystem
                {
                    type = typeof(RandCensus),
                    updateDelegate = () => { if (_depth == 0) Unlogged("phase:" + name, Random.state); },
                };
                subs[i].subSystemList = new[] { mark }.Concat(subs[i].subSystemList ?? Array.Empty<UnityEngine.LowLevel.PlayerLoopSystem>()).ToArray();
            }
            loop.subSystemList = subs;
            UnityEngine.LowLevel.PlayerLoop.SetPlayerLoop(loop);
        }

        public static void Close()
        {
            _out?.Dispose();
            _out = null;
        }
    }
}
