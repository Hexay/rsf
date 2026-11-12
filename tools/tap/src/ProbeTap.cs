using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading;
using HarmonyLib;
using Debug = UnityEngine.Debug;

namespace Rsf.Tap
{
    /// <summary>
    /// Function-level probes from `RSF_PROBES=<probes.toml>` to probe.jsonl beside tap.jsonl; spec and
    /// record format: docs/net/PROBES.md. Main thread only. The prefix encodes args/watch (pre-call)
    /// into the record; the finalizer adds `ret` and writes it, so nested records precede their parent's.
    /// </summary>
    internal static class ProbeTap
    {
        /// `RSF_PROBE_MAX_MB` (default 1024): probe.jsonl stops growing past it (vector probes with
        /// big graphs over a long scenario need more).
        private static readonly long MaxBytes =
            (long.TryParse(Environment.GetEnvironmentVariable("RSF_PROBE_MAX_MB"), out var mb) && mb > 0 ? mb : 1024) << 20;

        private sealed class Bound
        {
            public string Fn;
            public (string Name, int Index)[] Args;
            public (string Key, int Root, string[] Members)[] Watch;
            /// Index of the first BasePlayer parameter, else -1.
            public int UserArg;
            /// Shared by the fn's overloads.
            public Budget Budget;
            public VectorSpec Vector;
        }

        /// One probed call in flight: the record so far, and for a vector probe its `pre` snapshot.
        private sealed class Call
        {
            public StringBuilder Sb;
            public Bound B;
            public List<object> Nodes;
            public string Pre;
            public bool Skip;
        }

        private sealed class Budget
        {
            public int Cap;
            public long Second = -1;
            public int Count;
        }

        private const int This = -1, Missing = -2;

        private static readonly Dictionary<MethodBase, Bound> Bounds = new Dictionary<MethodBase, Bound>();
        private static readonly object Gate = new object();
        private static StreamWriter _out;
        private static int _mainThread;
        private static int _depth;
        private static long _seq, _records, _bytes, _dropped, _capped, _ticks;

        public static bool Armed => _out != null;

        public static void Arm(Harmony harmony, string dir)
        {
            var path = Environment.GetEnvironmentVariable("RSF_PROBES");
            if (string.IsNullOrEmpty(path)) return;
            List<ProbeSpec> specs;
            try { specs = ProbeConfig.Load(path); }
            catch (Exception ex) { Debug.LogError($"[rsf-tap] probes: {path}: {ex.Message}"); return; }
            _mainThread = Thread.CurrentThread.ManagedThreadId;
            _out = new StreamWriter(new FileStream(Path.Combine(dir, "probe.jsonl"), FileMode.Create, FileAccess.Write, FileShare.Read), new UTF8Encoding(false), 1 << 16);
            var prefix = new HarmonyMethod(typeof(ProbeTap), nameof(Prefix));
            var fin = new HarmonyMethod(typeof(ProbeTap), nameof(Finalizer));
            var finRet = new HarmonyMethod(typeof(ProbeTap), nameof(FinalizerRet));
            var patched = 0;
            foreach (var spec in specs)
            {
                var dot = spec.Fn.LastIndexOf('.');
                var type = AccessTools.TypeByName(spec.Fn.Substring(0, dot));
                var name = spec.Fn.Substring(dot + 1);
                var declared = type == null ? new List<MethodInfo>()
                    : AccessTools.GetDeclaredMethods(type).Where(m => m.Name == name && !m.IsGenericMethodDefinition).ToList();
                var methods = declared.Where(m => !m.IsAbstract).ToList();
                if (declared.Count == 0) Debug.LogWarning("[rsf-tap] probe fn missing: " + spec.Fn);
                var targets = methods.Select(m => (spec.Fn, m)).ToList();
                // an abstract base (FSMSlowTransitionBase.EvaluateAtInterval) still names its overrides
                if (spec.Overrides && type != null) targets.AddRange(Overrides(type, declared));
                var budget = new Budget { Cap = spec.Cap };
                var vector = VectorSpec.Bind(spec);
                foreach (var (fn, m) in targets)
                {
                    if (Bounds.ContainsKey(m)) continue;
                    try
                    {
                        Bounds[m] = Bind(spec, fn, m, budget, vector);
                        var ret = spec.Ret && m.ReturnType != typeof(void);
                        harmony.Patch(m, prefix: prefix, finalizer: ret ? finRet : fin);
                        patched++;
                    }
                    catch (Exception ex) { Debug.LogWarning($"[rsf-tap] probe {spec.Fn} not patched: {ex.Message}"); }
                }
            }
            Debug.Log($"[rsf-tap] probes: {patched} methods patched from {path}");
        }

        /// Every subclass's declared override of `methods` (same name and parameters), as `Sub.Method`.
        private static IEnumerable<(string, MethodInfo)> Overrides(Type type, List<MethodInfo> methods)
        {
            Type[] all;
            try { all = type.Assembly.GetTypes(); }
            catch (ReflectionTypeLoadException ex) { all = ex.Types.Where(t => t != null).ToArray(); }
            foreach (var sub in all.Where(t => t.IsSubclassOf(type)))
                foreach (var m in methods)
                {
                    var ps = m.GetParameters().Select(p => p.ParameterType).ToArray();
                    var o = sub.GetMethod(m.Name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly, null, ps, null);
                    if (o != null && !o.IsAbstract) yield return (sub.FullName + "." + m.Name, o);
                }
        }

        private static Bound Bind(ProbeSpec spec, string fn, MethodInfo m, Budget budget, VectorSpec vector)
        {
            var ps = m.GetParameters();
            int Index(string n) => n == "this" ? (m.IsStatic ? Missing : This) : Array.FindIndex(ps, p => p.Name == n) is var i && i >= 0 ? i : Missing;
            var args = spec.Args?.Select(a => (a, Index(a)))
                ?? ps.Where(p => ProbeValue.IsSimple(p.ParameterType)).Select(p => (p.Name, p.Position));
            return new Bound
            {
                Fn = fn,
                Vector = vector,
                Args = args.ToArray(),
                Watch = spec.Watch.Select(w => { var s = w.Split('.'); return (w, Index(s[0]), s); }).ToArray(),
                UserArg = Array.FindIndex(ps, p => typeof(BasePlayer).IsAssignableFrom(p.ParameterType.IsByRef ? p.ParameterType.GetElementType() : p.ParameterType)),
                Budget = budget,
            };
        }

        private static void Prefix(object __instance, object[] __args, MethodBase __originalMethod, out Call __state)
        {
            __state = null;
            if (_out == null || Thread.CurrentThread.ManagedThreadId != _mainThread || !Bounds.TryGetValue(__originalMethod, out var b)) return;
            var t0 = Stopwatch.GetTimestamp();
            var now = TapWriter.Seconds();
            if (OverBudget(b, now))
            {
                // A vector probe's skipped call still nests: `replay vectors` must not hand its
                // children to the next record of this depth.
                if (b.Vector != null)
                {
                    var skip = new StringBuilder(96);
                    skip.Append("{\"seq\":").Append(_seq++).Append(",\"fn\":");
                    ProbeValue.Str(skip, b.Fn);
                    skip.Append(",\"depth\":").Append(_depth++).Append(",\"skip\":true");
                    __state = new Call { Sb = skip, B = b, Skip = true };
                }
                _ticks += Stopwatch.GetTimestamp() - t0;
                return;
            }
            var sb = new StringBuilder(192);
            sb.Append("{\"t\":").Append(TapWriter.Format(now)).Append(",\"seq\":").Append(_seq++).Append(",\"fn\":");
            ProbeValue.Str(sb, b.Fn);
            sb.Append(",\"depth\":").Append(_depth++).Append(",\"ent\":");
            ProbeValue.Append(sb, OwnerOf(__instance));
            var user = b.UserArg >= 0 ? __args[b.UserArg] as BasePlayer : __instance as BasePlayer;
            sb.Append(",\"user\":");
            if (user == null) sb.Append("null");
            else sb.Append(((ulong)user.userID).ToString(CultureInfo.InvariantCulture));
            sb.Append(",\"v\":{");
            var first = true;
            foreach (var (name, i) in b.Args)
                Field(sb, ref first, name, i == Missing ? null : i == This ? __instance : __args[i]);
            foreach (var (key, root, members) in b.Watch)
                Field(sb, ref first, key, root == Missing ? null : ProbeValue.Walk(root == This ? __instance : __args[root], members, 1));
            __state = new Call { Sb = sb, B = b };
            if (b.Vector != null)
            {
                var pre = new StringBuilder(512);
                __state.Nodes = ProbeState.Snapshot(pre, b.Vector, ProbeState.Roots(b.Vector, __instance, __args), "pre", entry: true);
                __state.Pre = pre.ToString();
            }
            _ticks += Stopwatch.GetTimestamp() - t0;
        }

        /// `ent`: the networkable `this`, or for Gen2 AI parts (FSM states, transitions, components) their owner.
        private static BaseNetworkable OwnerOf(object o)
        {
            switch (o)
            {
                case BaseNetworkable n: return n;
                case Rust.Ai.Gen2.FSMStateBase s: return s.Owner;
                case Rust.Ai.Gen2.FSMTransitionBase t: return t.Owner;
                case UnityEngine.Component c when c.GetType().Namespace == "Rust.Ai.Gen2": return c.GetComponent<BaseNetworkable>();
                default: return null;
            }
        }

        /// Past the fn's cap this wall second: the first call over it writes the `capped` marker
        /// (docs/net/PROBES.md § Caps), the rest of the second records nothing.
        private static bool OverBudget(Bound b, double now)
        {
            var bu = b.Budget;
            if (bu.Cap <= 0) return false;
            var sec = (long)now;
            if (sec != bu.Second)
            {
                bu.Second = sec;
                bu.Count = 0;
            }
            if (++bu.Count <= bu.Cap) return false;
            if (bu.Count == bu.Cap + 1)
            {
                var sb = new StringBuilder(96);
                sb.Append("{\"t\":").Append(TapWriter.Format(now)).Append(",\"seq\":").Append(_seq++).Append(",\"fn\":");
                ProbeValue.Str(sb, b.Fn);
                sb.Append(",\"capped\":true}\n");
                Write(sb);
            }
            _capped++;
            return true;
        }

        private static void Field(StringBuilder sb, ref bool first, string key, object value)
        {
            if (!first) sb.Append(',');
            first = false;
            ProbeValue.Str(sb, key);
            sb.Append(':');
            ProbeValue.Append(sb, value);
        }

        private static Exception Finalizer(Exception __exception, Call __state)
        {
            if (__state != null) Finish(__state, false, null, __exception != null);
            return __exception;
        }

        private static Exception FinalizerRet(Exception __exception, Call __state, object __result)
        {
            if (__state != null) Finish(__state, true, __exception == null ? __result : null, __exception != null);
            return __exception;
        }

        private static void Finish(Call call, bool hasRet, object ret, bool threw)
        {
            var t0 = Stopwatch.GetTimestamp();
            _depth--;
            var sb = call.Sb;
            if (call.Skip)
            {
                Write(sb.Append("}\n"));
                _ticks += Stopwatch.GetTimestamp() - t0;
                return;
            }
            if (hasRet)
            {
                if (sb[sb.Length - 1] != '{') sb.Append(',');
                sb.Append("\"ret\":");
                ProbeValue.Append(sb, ret);
            }
            sb.Append('}');
            if (call.Pre != null)
            {
                sb.Append(call.Pre);
                ProbeState.Snapshot(sb, call.B.Vector, call.Nodes, "post", entry: false);
                if (threw) sb.Append(",\"threw\":true");
            }
            sb.Append("}\n");
            Write(sb);
            _ticks += Stopwatch.GetTimestamp() - t0;
        }

        private static void Write(StringBuilder sb)
        {
            lock (Gate)
            {
                if (_out != null && _bytes + sb.Length <= MaxBytes)
                {
                    _bytes += sb.Length;
                    _out.Write(sb.ToString());
                    _records++;
                }
                else _dropped++;
            }
        }

        public static void Flush()
        {
            lock (Gate) _out?.Flush();
        }

        public static string Close()
        {
            lock (Gate)
            {
                _out?.Dispose();
                _out = null;
            }
            return Summary();
        }

        public static string Summary()
        {
            var ms = _ticks * 1000.0 / Stopwatch.Frequency;
            return $"{{\"records\":{_records},\"dropped\":{_dropped},\"capped\":{_capped},\"bytes\":{_bytes},\"ms\":{ms.ToString("F1", CultureInfo.InvariantCulture)}}}";
        }
    }
}
