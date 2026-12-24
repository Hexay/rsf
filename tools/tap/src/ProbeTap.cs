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
    internal static partial class ProbeTap
    {
        private sealed class Bound
        {
            public string Fn;
            public (string Name, int Index)[] Args, Outs;
            public string StreamParam;
            public (string Key, int Root, string[] Members)[] Watch;
            /// Index of the first BasePlayer parameter, else -1.
            public int UserArg;
            /// Shared by the fn's overloads.
            public Budget Budget;
            public VectorSpec Vector;
            public ProbeWhen When;
            /// `when.args` keys → (root, members) as `Watch`.
            public Dictionary<string, (int Root, string[] Members)> WhenPaths;
            public int Stack;
            public bool Frame;
            /// Calls in flight of this fn, when some spec is `within` it; the parent's, for that spec.
            public Flight Own, Within;
            public string SpecFn, WithinFn;
        }

        private sealed class Flight { public int N; }

        /// One probed call in flight: the record so far, and for a vector probe its `pre` snapshot.
        private sealed class Call
        {
            public StringBuilder Sb;
            public Bound B;
            public List<object> Nodes;
            public object Self;
            public object[] Args;
            public Dictionary<object, ulong> Ids;
            public string Pre;
            public bool Skip;
            /// Not recorded; only ends the call's flight.
            public bool Silent;
            /// Past its own limit under a full record: args and ret only (docs/net/PROBES.md § Caps).
            public bool Light;
            /// Light records written under this one.
            public int Lights;
            /// The probed call this one runs in.
            public Call Parent;
            /// The `Outs` after the call, by position (ProbeOut).
            public Dictionary<int, object> Exit;
            /// `this`'s net id, 0 = none.
            public ulong Ent;
            /// A console command's Arg: its Reply is recorded as `ret`.
            public ConsoleSystem.Arg Console;
            /// A vector probe's SaveInfo msg: written as the record's `msg` after the call (ProbeSave).
            public ProtoBuf.Entity Msg;
            public StreamArg Stream;
            /// A `max` probe's skipped call: `Sb` is null and its skip line is written at exit only when
            /// a record was written while it ran (`_records` moved past this).
            public long RecordsAtEntry;
            /// Of the call's line, for a skip line written at exit.
            public long Seq;
            public int Depth;
        }

        private sealed class Budget
        {
            public int Cap;
            /// `max`: records per arm; `Recorded` counts them.
            public int Max, Recorded;
            public long Second = -1;
            public int Count;
            /// `changes`: each entity's last written `ret` text; emptied at every rsf.mark (`Mark`).
            public Dictionary<ulong, string> Last;
        }

        private const int This = -1, Missing = -2;

        private static readonly Dictionary<MethodBase, Bound> Bounds = new Dictionary<MethodBase, Bound>();
        private static readonly object Gate = new object();
        private static StreamWriter _out;
        private static int _mainThread;
        private static int _depth, _open;
        private static Call _top;
        /// Light records per full one; a callee past them is a skip line, which makes the caller's vector partial.
        private const int MaxLights = 256;
        /// Set while the tap reads game state for a record: its own calls to probed getters aren't the game's.
        [ThreadStatic] private static bool _busy;
        private static long _seq, _records, _bytes, _dropped, _capped, _maxed, _ticks;

        public static bool Armed => _out != null;

        private static Bound Bind(ProbeSpec spec, string fn, MethodInfo m, Budget budget, VectorSpec vector)
        {
            var ps = m.GetParameters();
            int Index(string n) => n == "this" ? (m.IsStatic ? Missing : This) : Array.FindIndex(ps, p => p.Name == n) is var i && i >= 0 ? i : Missing;
            // a path not rooted at `this` or a param is a member of `this` (`currentPopulation`)
            (int, string[]) Rooted(string w)
            {
                var s = w.Split('.');
                var i = Index(s[0]);
                return i == Missing && !m.IsStatic && s[0] != "this" ? (This, new[] { "this" }.Concat(s).ToArray()) : (i, s);
            }
            var args = spec.Args?.Select(a => (a, Index(a)))
                ?? ps.Where(p => vector != null ? !p.IsOut && !p.ParameterType.IsPointer : ProbeValue.IsArg(p.ParameterType))
                    .Select(p => (p.Name, p.Position));
            return new Bound
            {
                Fn = fn,
                Vector = vector,
                Args = args.ToArray(),
                Outs = vector == null ? Array.Empty<(string, int)>() : vector.Sphere == null ? Outs(m) : Outs(m).Concat(ProbeSphere.Filled(m)).ToArray(),
                StreamParam = Array.Find(m.GetParameters(), p => typeof(System.IO.Stream).IsAssignableFrom(p.ParameterType))?.Name,
                Watch = spec.Watch.Select(w => { var (i, s) = Rooted(w); return (w, i, s); }).ToArray(),
                UserArg = Array.FindIndex(ps, p => typeof(BasePlayer).IsAssignableFrom(p.ParameterType.IsByRef ? p.ParameterType.GetElementType() : p.ParameterType)),
                Budget = budget,
                When = spec.When,
                WhenPaths = spec.When?.Args.ToDictionary(a => a.Key, a => Rooted(a.Key)),
                Stack = spec.Stack,
                Frame = spec.Frame,
                SpecFn = spec.Fn,
                WithinFn = spec.Within,
            };
        }

        private static bool Admits(Bound b, object inst, object[] args, BasePlayer user, double now) =>
            b.When == null || b.When.Admits(ProbeTargets.OwnerOf(inst), user, now, k =>
            {
                var (root, members) = b.WhenPaths[k];
                var sb = new StringBuilder();
                ProbeValue.Append(sb, root == Missing ? null : ProbeValue.Walk(root == This ? inst : args[root], members, 1));
                return sb.ToString();
            });

        /// A throw out of a prefix makes Harmony skip the game's method, so a call whose record fails becomes a
        /// `failed` skip line: its callees keep their depth and its caller's vector knows a callee is missing.
        private static void Prefix(object __instance, object[] __args, MethodBase __originalMethod, out Call __state)
        {
            __state = null;
            if (_busy || _held || _out == null || EntitySave.Saving || Thread.CurrentThread.ManagedThreadId != _mainThread || !Bounds.TryGetValue(__originalMethod, out var b)) return;
            if (b.Within != null && b.Within.N == 0) return;
            var (depth, open, flights) = (_depth, _open, b.Own?.N ?? 0);
            _busy = true;
            try { Enter(b, __instance, __args, out __state); }
            catch (Exception ex)
            {
                __state = new Call { Sb = SkipLine(b.Fn, _seq++, depth, failed: true), B = b, Skip = true };
                _depth = depth + 1;
                _open = open;
                if (b.Own != null) b.Own.N = flights + 1;
                Fail(b.Fn, "entry", ex);
            }
            finally { _busy = false; }
            if (__state == null || __state.Silent) return;
            __state.Parent = _top;
            _top = __state;
        }

        /// An unrecorded call's line, without its closing brace.
        private static StringBuilder SkipLine(string fn, long seq, int depth, bool failed = false)
        {
            var sb = new StringBuilder(96);
            sb.Append("{\"seq\":").Append(seq).Append(",\"fn\":");
            ProbeValue.Str(sb, fn);
            sb.Append(",\"depth\":").Append(depth);
            if (failed) sb.Append(",\"failed\":true");
            return sb.Append(",\"skip\":true");
        }

        private static void Enter(Bound b, object __instance, object[] __args, out Call __state)
        {
            __state = null;
            var t0 = Stopwatch.GetTimestamp();
            if (b.Own != null) b.Own.N++;
            var now = TapWriter.Seconds();
            var user = b.UserArg >= 0 ? __args[b.UserArg] as BasePlayer : __instance as BasePlayer;
            var light = !Admits(b, __instance, __args, user, now) || OverBudget(b, now);
            if (light && (b.Vector == null || _top == null || _top.Skip || _top.Light || _top.B.Vector == null || _top.Lights++ >= MaxLights))
            {
                // A vector probe's skipped call still nests: `replay vectors` must not hand its
                // children to the next record of this depth.
                // under an open record it is that record's callee: its line is written now, as without `max`
                if (b.Vector != null && b.Budget.Max > 0 && _open == 0)
                    __state = new Call { B = b, Skip = true, RecordsAtEntry = _records, Seq = _seq++, Depth = _depth++ };
                else if (b.Vector != null)
                    __state = new Call { Sb = SkipLine(b.Fn, _seq++, _depth++), B = b, Skip = true };
                else if (b.Own != null) __state = new Call { B = b, Silent = true };
                _ticks += Stopwatch.GetTimestamp() - t0;
                return;
            }
            var sb = new StringBuilder(192);
            var (seq, depth) = (_seq++, _depth++);
            sb.Append("{\"t\":").Append(TapWriter.Format(now)).Append(",\"seq\":").Append(seq).Append(",\"fn\":");
            ProbeValue.Str(sb, b.Fn);
            sb.Append(",\"depth\":").Append(depth).Append(",\"enc\":").Append(ProbeValue.Encoding);
            if (light) sb.Append(",\"light\":true");
            else if (b.Vector != null) sb.Append(MapKey());
            if (b.Frame)
                sb.Append(",\"f\":").Append(UnityEngine.Time.frameCount.ToString(CultureInfo.InvariantCulture))
                    .Append(",\"tt\":").Append(((uint)BitConverter.SingleToInt32Bits(UnityEngine.Time.time)).ToString(CultureInfo.InvariantCulture));
            sb.Append(",\"ent\":");
            var owner = ProbeTargets.OwnerOf(__instance);
            if (owner == null && b.Vector != null && __instance is UnityEngine.Component comp) owner = ProbeLocate.Host(comp);
            ProbeValue.NetId(sb, owner);
            sb.Append(",\"user\":");
            if (user == null) sb.Append("null");
            else sb.Append(((ulong)user.userID).ToString(CultureInfo.InvariantCulture));
            if (b.Stack > 0) ProbeWhen.AppendStack(sb, b.Stack);
            sb.Append(",\"v\":{");
            var first = true;
            foreach (var (name, i) in b.Args)
                Arg(sb, ref first, name, i == Missing ? new Unrecorded(b.Fn, "no param " + name) : i == This ? __instance : __args[i], b.Vector != null);
            foreach (var (key, root, members) in b.Watch)
                ProbeValue.Field(sb, ref first, key, root == Missing ? new Unrecorded(b.Fn, "no param " + members[0]) : ProbeValue.Walk(root == This ? __instance : __args[root], members, 1));
            __state = new Call { Sb = sb, B = b, Seq = seq, Depth = depth, Ent = owner?.net?.ID.Value ?? 0, Console = Array.Find(__args, a => a is ConsoleSystem.Arg) as ConsoleSystem.Arg, Light = light };
            if (light)
            {
                _ticks += Stopwatch.GetTimestamp() - t0;
                return;
            }
            _open++;
            if (b.Vector != null)
            {
                if (Array.Find(__args, a => a is BaseNetworkable.SaveInfo) is BaseNetworkable.SaveInfo si) __state.Msg = si.msg;
                if (b.StreamParam != null && Array.Find(__args, a => a is System.IO.Stream) is System.IO.Stream stream)
                    __state.Stream = new StreamArg { Name = b.StreamParam, Stream = stream, From = ProbeStream.Length(stream) };
                var pre = new StringBuilder(512);
                __state.Ids = new Dictionary<object, ulong>(RefEq.Instance);
                (__state.Self, __state.Args) = (__instance, __args);
                __state.Nodes = ProbeState.Snapshot(pre, b.Vector, ProbeState.Roots(b.Vector, __instance, __args), __instance, __args, "pre", entry: true, __state.Ids);
                __state.Pre = pre.ToString();
            }
            _ticks += Stopwatch.GetTimestamp() - t0;
        }

        /// Past the fn's cap this second: the first call over it writes the `capped` marker, the rest
        /// records nothing. Det runs count det-clock seconds, the whole boot before det frame 0 as one
        /// (docs/net/PROBES.md § Caps).
        private static bool OverBudget(Bound b, double now)
        {
            var bu = b.Budget;
            if (bu.Max <= 0) return OverCap(b, now);
            if (bu.Recorded >= bu.Max)
            {
                _maxed++;
                return true;
            }
            if (OverCap(b, now)) return true;
            bu.Recorded++;
            return false;
        }

        private static bool OverCap(Bound b, double now)
        {
            var bu = b.Budget;
            if (bu.Cap <= 0) return false;
            var sec = !DetMode.Clocked ? (long)now : DetClock.StartFrame < 0 ? long.MinValue : (long)DetClock.RealtimeD();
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

        private static void Key(StringBuilder sb, ref bool first, string key)
        {
            if (!first) sb.Append(',');
            first = false;
            ProbeValue.Str(sb, key);
            sb.Append(':');
        }

        /// An arg: a vector probe's SaveInfo with its msg, else as a state value.
        private static void Arg(StringBuilder sb, ref bool first, string key, object value, bool vector)
        {
            Key(sb, ref first, key);
            if (vector && value is BaseNetworkable.SaveInfo si) ProbeSave.Append(sb, si, msg: true);
            else if (vector && value is BaseNetworkable.LoadInfo li) ProbeSave.AppendLoad(sb, li);
            else if (!vector || !ProbeItem.Append(sb, value)) ProbeValue.Append(sb, value);
        }

        private static Exception Finalizer(Exception __exception, Call __state)
        {
            if (__state != null) Finish(__state, __state.Console != null, __state.Console?.Reply, __exception != null);
            return __exception;
        }

        private static Exception FinalizerRet(Exception __exception, Call __state, object __result)
        {
            if (__state != null) Finish(__state, true, __exception == null ? __result : null, __exception != null);
            return __exception;
        }

        /// At rsf.mark: a window's slice starts there, so each `changes` probe writes every entity's next call.
        public static void Mark()
        {
            foreach (var b in Bounds.Values) b.Budget.Last?.Clear();
        }

        private static void Finish(Call call, bool hasRet, object ret, bool threw)
        {
            _busy = true;
            try { Exit(call, hasRet, ret, threw); }
            catch (Exception ex)
            {
                Fail(call.B.Fn, "exit", ex);
                Write(SkipLine(call.B.Fn, call.Seq, call.Depth, failed: true).Append("}\n"));
            }
            finally { _busy = false; }
        }

        private static void Exit(Call call, bool hasRet, object ret, bool threw)
        {
            if (call.B.Own != null) call.B.Own.N--;
            if (call.Silent) return;
            var t0 = Stopwatch.GetTimestamp();
            _depth--;
            _top = call.Parent;
            if (!call.Skip && !call.Light) _open--;
            var sb = call.Sb;
            if (call.Skip && sb == null)
            {
                if (_records != call.RecordsAtEntry)
                    Write(SkipLine(call.B.Fn, call.Seq, call.Depth).Append("}\n"));
                _ticks += Stopwatch.GetTimestamp() - t0;
                return;
            }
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
                var at = sb.Length;
                ProbeValue.Append(sb, ret);
                var last = call.B.Budget.Last;
                if (last != null && call.Ent != 0)
                {
                    var text = sb.ToString(at, sb.Length - at);
                    if (last.TryGetValue(call.Ent, out var prev) && prev == text)
                    {
                        _ticks += Stopwatch.GetTimestamp() - t0;
                        return;
                    }
                    last[call.Ent] = text;
                }
            }
            sb.Append('}');
            if ((call.Exit != null || call.Stream != null) && !threw)
            {
                sb.Append(",\"out\":{");
                var first = true;
                if (call.Exit != null)
                    foreach (var (name, i) in call.B.Outs)
                        Arg(sb, ref first, name, call.Exit.TryGetValue(i, out var value) ? value : new Unrecorded(call.B.Fn, "no exit value"), vector: true);
                if (call.Stream != null)
                {
                    Key(sb, ref first, call.Stream.Name);
                    ProbeStream.Append(sb, call.Stream.Stream, call.Stream.From);
                }
                sb.Append('}');
            }
            if (call.Msg != null)
            {
                sb.Append(",\"msg\":");
                ProbeSave.Msg(sb, call.Msg);
            }
            if (call.Pre != null)
            {
                sb.Append(call.Pre);
                ProbeState.Snapshot(sb, call.B.Vector, call.Nodes, call.Self, call.Args, "post", entry: false, call.Ids);
            }
            if (call.Light && call.B.Vector.Rng) sb.Append(",\"post\":{\"rng\":").Append(RandTap.Ints(UnityEngine.Random.state)).Append('}');
            // its `ret` is null without being the fn's
            if (threw) sb.Append(",\"threw\":true");
            sb.Append("}\n");
            Write(sb);
            _ticks += Stopwatch.GetTimestamp() - t0;
        }
    }
}
