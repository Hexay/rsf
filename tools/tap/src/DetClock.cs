using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Reflection;
using System.Reflection.Emit;
using HarmonyLib;
using UnityEngine;
using Debug = UnityEngine.Debug;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DETERMINISM's wall-clock replacements: every call site in the game assemblies that reads
    /// realtime, Stopwatch, DateTime[Offset].Now/UtcNow, Environment.TickCount, Time.frameCount or seeds
    /// System.Random from the clock is rewritten to a frame clock (frames since start × the fixed step;
    /// frameCount to FrameBase + frames since start). Unity's Time getters are
    /// InternalCalls Harmony can't patch, so the callers are transpiled instead. See
    /// research/determinism-spike.md.
    /// </summary>
    internal static class DetClock
    {
        private static readonly DateTime Epoch = new DateTime(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc);
        internal static double Step = 1.0 / 32;
        internal static int Seed;
        private static int _randoms;

        /// Frozen at Boot through loading (its frame count follows disk and threads), then Boot +
        /// Step per frame from the server-start frame. Stopwatches keep wall time while loading.
        internal const double Boot = 3600;
        internal static int StartFrame = -1;
        private static bool Wall => StartFrame < 0;
        private static double Seconds => Wall ? Boot : Boot + (Time.frameCount - StartFrame) * Step;
        public static float Realtime() => (float)Seconds;
        public static double RealtimeD() => Seconds;
        public static double Timestamp() => (Epoch - DateTime.UnixEpoch).TotalSeconds + Seconds;
        public static DateTime UtcNow() => Epoch.AddSeconds(Seconds);
        public static DateTime Now() => UtcNow();
        public static DateTimeOffset OffsetUtcNow() => new DateTimeOffset(UtcNow());
        /// Time.frameCount from the start frame: FrameBase + frames since start (boot's count follows the
        /// disk). FrameBase is above any boot count, so frame stamps taken during boot never equal one
        /// after, and FrameBase % 64 == 0 keeps AntiHack's terrain timeslice on the start-relative frame.
        internal const int FrameBase = 1 << 24;
        public static int FrameCount() => Wall ? Time.frameCount : FrameBase + (Time.frameCount - StartFrame);
        public static int TickCount() => (int)(Seconds * 1000);
        public static long GetTimestamp() => Wall ? Stopwatch.GetTimestamp() : (long)(Seconds * Stopwatch.Frequency);
        // Within one frame no time passes: every frame budget is unlimited.
        public static TimeSpan Elapsed(Stopwatch sw) => Wall ? sw.Elapsed : TimeSpan.Zero;
        public static long ElapsedMs(Stopwatch sw) => Wall ? sw.ElapsedMilliseconds : 0;
        public static long ElapsedTicks(Stopwatch sw) => Wall ? sw.ElapsedTicks : 0;
        // RealTimeSince/Until's operators are small enough for Mono to inline their original IL
        // into callers, past the transpiled body: their callers are rewritten too.
        private static readonly AccessTools.StructFieldRef<RealTimeSince, float> SinceTime = AccessTools.StructFieldRefAccess<RealTimeSince, float>("time");
        private static readonly AccessTools.StructFieldRef<RealTimeUntil, float> UntilTime = AccessTools.StructFieldRefAccess<RealTimeUntil, float>("time");
        public static float SinceToFloat(RealTimeSince ts) => Realtime() - SinceTime(ref ts);
        public static RealTimeSince FloatToSince(float v) { var r = default(RealTimeSince); SinceTime(ref r) = Realtime() - v; return r; }
        public static float UntilToFloat(RealTimeUntil ts) => UntilTime(ref ts) - Realtime();
        public static RealTimeUntil FloatToUntil(float v) { var r = default(RealTimeUntil); UntilTime(ref r) = Realtime() + v; return r; }

        /// new System.Random(): the n-th call since the start frame's Reseed.
        public static System.Random NewRandom()
        {
            LogId("random", ++_randoms);
            return new System.Random(Seed + 7919 * _randoms);
        }

        /// Guid.NewGuid (respawn ids, EventRecord, projectile groups, …): the n-th call since the start
        /// frame's Reseed. Bytes are System.Random.NextBytes, no v4 bits.
        private static int _guids;
        public static Guid NewGuid()
        {
            LogId("guid", ++_guids);
            var b = new byte[16];
            new System.Random(Seed * 31 + 104729 * _guids).NextBytes(b);
            return new Guid(b);
        }

        /// At the start frame (DetMode.Reseed): both counters from 0, and det-ids.jsonl from here on.
        internal static void ResetIds(string dir)
        {
            _randoms = _guids = 0;
            _ids = new System.IO.StreamWriter(System.IO.Path.Combine(dir, "det-ids.jsonl"), false, new System.Text.UTF8Encoding(false), 1 << 14);
        }

        internal static void CloseIds()
        {
            _ids?.Dispose();
            _ids = null;
        }

        private static System.IO.StreamWriter _ids;

        /// det-ids.jsonl: {"f","kind","n","caller"}, the caller being the first frame outside DetClock.
        private static void LogId(string kind, int n)
        {
            if (_ids == null) return;
            // a transpiled caller runs as Harmony's replacement: name the original
            var m = Harmony.GetOriginalMethodFromStackframe(new StackFrame(2, false));
            var caller = m == null ? "?" : m.DeclaringType?.FullName + "." + m.Name;
            _ids.WriteLine($"{{\"f\":{Time.frameCount - StartFrame},\"kind\":\"{kind}\",\"n\":{n},\"caller\":\"{caller}\"}}");
        }

        private static readonly Dictionary<MethodBase, MethodInfo> Map = new Dictionary<MethodBase, MethodInfo>();
        internal static int Rewritten;

        private static void Add(MethodBase from, string to)
        {
            if (from == null) { Debug.LogWarning("[rsf-det] clock source missing for " + to); return; }
            Map[from] = AccessTools.Method(typeof(DetClock), to);
        }

        private static void BuildMap()
        {
            var time = typeof(Time);
            Add(AccessTools.PropertyGetter(time, "realtimeSinceStartup"), nameof(Realtime));
            Add(AccessTools.PropertyGetter(time, "realtimeSinceStartupAsDouble"), nameof(RealtimeD));
            Add(AccessTools.PropertyGetter(time, "unscaledTime"), nameof(Realtime));
            Add(AccessTools.PropertyGetter(time, "unscaledTimeAsDouble"), nameof(RealtimeD));
            Add(AccessTools.PropertyGetter(typeof(Network.TimeEx), "realtimeSinceStartup"), nameof(RealtimeD));
            Add(AccessTools.PropertyGetter(typeof(Network.TimeEx), "currentTimestamp"), nameof(Timestamp));
            Add(AccessTools.PropertyGetter(typeof(DateTime), "Now"), nameof(Now));
            Add(AccessTools.PropertyGetter(typeof(DateTime), "UtcNow"), nameof(UtcNow));
            Add(AccessTools.PropertyGetter(typeof(DateTimeOffset), "UtcNow"), nameof(OffsetUtcNow));
            Add(AccessTools.PropertyGetter(typeof(DateTimeOffset), "Now"), nameof(OffsetUtcNow));
            Add(AccessTools.PropertyGetter(time, "frameCount"), nameof(FrameCount));
            Add(AccessTools.PropertyGetter(typeof(Environment), "TickCount"), nameof(TickCount));
            Add(AccessTools.Method(typeof(Stopwatch), "GetTimestamp"), nameof(GetTimestamp));
            Add(AccessTools.PropertyGetter(typeof(Stopwatch), "Elapsed"), nameof(Elapsed));
            Add(AccessTools.PropertyGetter(typeof(Stopwatch), "ElapsedMilliseconds"), nameof(ElapsedMs));
            Add(AccessTools.PropertyGetter(typeof(Stopwatch), "ElapsedTicks"), nameof(ElapsedTicks));
            Add(AccessTools.Constructor(typeof(System.Random), Type.EmptyTypes), nameof(NewRandom));
            Add(AccessTools.Method(typeof(Guid), nameof(Guid.NewGuid)), nameof(NewGuid));
            Add(AccessTools.Method(typeof(RealTimeSince), "op_Implicit", new[] { typeof(RealTimeSince) }), nameof(SinceToFloat));
            Add(AccessTools.Method(typeof(RealTimeSince), "op_Implicit", new[] { typeof(float) }), nameof(FloatToSince));
            Add(AccessTools.Method(typeof(RealTimeUntil), "op_Implicit", new[] { typeof(RealTimeUntil) }), nameof(UntilToFloat));
            Add(AccessTools.Method(typeof(RealTimeUntil), "op_Implicit", new[] { typeof(float) }), nameof(FloatToUntil));
        }

        /// The assemblies whose callers are rewritten; the network layer keeps wall time (timeouts).
        private static readonly string[] Targets = (Environment.GetEnvironmentVariable("RSF_DET_ASMS")
            ?? "Assembly-CSharp,Rust.Global,Facepunch.UnityEngine,Rust.Data,Facepunch.Console,Facepunch.Unity,Facepunch.System").Split(',');

        public static void Arm(Harmony harmony)
        {
            BuildMap();
            var sw = Stopwatch.StartNew();
            var transpiler = new HarmonyMethod(typeof(DetClock), nameof(Transpiler));
            int scanned = 0, failed = 0;
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies().Where(a => Targets.Contains(a.GetName().Name)))
                foreach (var m in Callers(asm))
                {
                    scanned++;
                    try { harmony.Patch(m, transpiler: transpiler); }
                    catch (Exception ex) { if (failed++ < 5) Debug.LogWarning($"[rsf-det] {m.DeclaringType}.{m.Name} not patched: {ex.Message}"); }
                }
            Debug.Log($"[rsf-det] clock: {scanned} callers patched ({failed} failed), {Rewritten} sites rewritten, {sw.ElapsedMilliseconds} ms");
        }

        private static IEnumerable<CodeInstruction> Transpiler(IEnumerable<CodeInstruction> instructions)
        {
            foreach (var ins in instructions)
            {
                if (ins.operand is MethodBase mb && Map.TryGetValue(mb, out var to)
                    && (ins.opcode == OpCodes.Call || ins.opcode == OpCodes.Callvirt || ins.opcode == OpCodes.Newobj))
                {
                    ins.opcode = OpCodes.Call;
                    ins.operand = to;
                    Rewritten++;
                }
                yield return ins;
            }
        }

        // load-time waits: on the frozen boot clock they never end
        private static bool SkipType(Type t) => t.FullName.Contains("WaitForSecondsRealtime") || t.FullName.StartsWith("LeanTester");

        private static IEnumerable<MethodBase> Callers(Assembly asm) => IlScan.Callers(asm, Map.ContainsKey, SkipType);
    }
}
