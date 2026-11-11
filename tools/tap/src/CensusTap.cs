using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Emit;
using System.Runtime.CompilerServices;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Debug = UnityEngine.Debug;

namespace Rsf.Tap
{
    /// <summary>
    /// Call census (RSF_TAP_CENSUS=1): a counter transpiled into the head of every patchable
    /// Assembly-CSharp method, dumped to census.json every 60 s. Format, cost and caveats:
    /// tools/rsre/README.md § census.
    /// </summary>
    internal static class CensusTap
    {
        private const float DumpEvery = 60f;
        private const int BenchCalls = 20_000_000;

        // Indexed by metadata token row; the last slot is the overhead bench's own target.
        public static long[] Counts;

        private static Module _module;
        private static Harmony _harmony;
        private static string _path, _mvid;
        private static int _patched, _failed, _skipped;
        private static double _patchMs, _benchPlainNs, _benchPatchedNs;
        private static float _nextDump;
        private static readonly List<string> Failures = new List<string>();
        private static DateTime _counting;

        public static bool Armed => Counts != null;

        public static void Arm(Harmony h, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_CENSUS") != "1") return;
            _module = typeof(BaseEntity).Module;
            _mvid = _module.ModuleVersionId.ToString();
            _path = Path.Combine(dir, "census.json");
            _harmony = h;
            h.Patch(AccessTools.Method(typeof(ServerMgr), "Initialize"), prefix: new HarmonyMethod(typeof(CensusTap), nameof(PatchAll)));
        }

        // Deferred to ServerMgr.Initialize (convars applied, nothing loaded yet): see README § census.
        private static void PatchAll()
        {
            if (Armed) return;
            var h = _harmony;
            var methods = _module.GetTypes().SelectMany(Declared).ToList();
            Counts = new long[methods.Select(m => m.MetadataToken & 0xFFFFFF).DefaultIfEmpty(0).Max() + 2];
            var tr = new HarmonyMethod(typeof(CensusTap), nameof(Transpiler));
            Bench(h, tr);
            var sw = Stopwatch.StartNew();
            foreach (var m in methods)
            {
                if (!Patchable(m)) { _skipped++; continue; }
                try
                {
                    h.Patch(m, transpiler: tr);
                    _patched++;
                }
                catch (Exception ex)
                {
                    _failed++;
                    if (Failures.Count < 200) Failures.Add(m.DeclaringType?.FullName + "::" + m.Name + ": " + ex.GetType().Name);
                }
            }
            _patchMs = sw.Elapsed.TotalMilliseconds;
            _counting = DateTime.UtcNow;
            Debug.Log($"[rsf-tap] census: {_patched} patched, {_failed} failed, {_skipped} skipped in {_patchMs / 1000:F1}s; " +
                      $"bench {_benchPlainNs:F2} -> {_benchPatchedNs:F2} ns/call");
            Dump();
        }

        private static IEnumerable<MethodBase> Declared(Type t)
        {
            const BindingFlags all = BindingFlags.DeclaredOnly | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static;
            try { return t.GetMethods(all).Cast<MethodBase>().Concat(t.GetConstructors(all)).ToList(); }
            catch (Exception) { return Enumerable.Empty<MethodBase>(); }
        }

        // Gotcha: patching breaks struct methods; README § census.
        private static readonly HashSet<string> Excluded = new HashSet<string>(
            (Environment.GetEnvironmentVariable("RSF_TAP_CENSUS_EXCLUDE") ?? "").Split(','));

        // Constructors are skipped: their counts mirror the allocations' callers anyway.
        private static bool Patchable(MethodBase m) =>
            !m.IsConstructor && !m.IsAbstract && !m.ContainsGenericParameters && !(m.DeclaringType?.ContainsGenericParameters ?? true)
            && !m.DeclaringType.IsValueType && !Excluded.Contains(m.DeclaringType.FullName)
            && (m.MethodImplementationFlags & (MethodImplAttributes.InternalCall | MethodImplAttributes.Runtime)) == 0
            && (m.Attributes & MethodAttributes.PinvokeImpl) == 0 && m.GetMethodBody() != null;

        private static IEnumerable<CodeInstruction> Transpiler(IEnumerable<CodeInstruction> instructions, MethodBase original)
        {
            var slot = original.Module == _module ? original.MetadataToken & 0xFFFFFF : Counts.Length - 1;
            yield return new CodeInstruction(OpCodes.Ldsfld, AccessTools.Field(typeof(CensusTap), nameof(Counts)));
            yield return new CodeInstruction(OpCodes.Ldc_I4, slot);
            yield return new CodeInstruction(OpCodes.Ldelema, typeof(long));
            yield return new CodeInstruction(OpCodes.Dup);
            yield return new CodeInstruction(OpCodes.Ldind_I8);
            yield return new CodeInstruction(OpCodes.Ldc_I4_1);
            yield return new CodeInstruction(OpCodes.Conv_I8);
            yield return new CodeInstruction(OpCodes.Add);
            yield return new CodeInstruction(OpCodes.Stind_I8);
            foreach (var ins in instructions) yield return ins;
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private static int BenchTarget(int x) => x + 1;

        /// Per-call cost of the counter + Harmony's detour, on a non-inlined trivial method.
        private static void Bench(Harmony h, HarmonyMethod tr)
        {
            double Run()
            {
                var acc = 0;
                for (var i = 0; i < 1000; i++) acc = BenchTarget(acc);
                var sw = Stopwatch.StartNew();
                for (var i = 0; i < BenchCalls; i++) acc = BenchTarget(acc);
                return sw.Elapsed.TotalMilliseconds * 1e6 / BenchCalls + (acc == -1 ? 1 : 0);
            }
            try
            {
                _benchPlainNs = Run();
                h.Patch(AccessTools.Method(typeof(CensusTap), nameof(BenchTarget)), transpiler: tr);
                _benchPatchedNs = Run();
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] census bench failed: " + ex.Message); }
        }

        public static void Tick()
        {
            if (!Armed || Time.realtimeSinceStartup < _nextDump) return;
            _nextDump = Time.realtimeSinceStartup + DumpEvery;
            Dump();
        }

        /// Written whole to a temp file, then moved over the last dump.
        public static void Dump()
        {
            if (!Armed) return;
            try
            {
                var inv = CultureInfo.InvariantCulture;
                var sb = new StringBuilder(1 << 20);
                var cpu = Process.GetCurrentProcess().TotalProcessorTime.TotalSeconds;
                var total = Counts.Take(Counts.Length - 1).Sum();
                sb.Append("{\"assembly\":\"Assembly-CSharp\",\"mvid\":\"").Append(_mvid)
                  .Append("\",\"started\":\"").Append(_counting.ToString("o", inv))
                  .Append("\",\"wall_s\":").Append((DateTime.UtcNow - _counting).TotalSeconds.ToString("F1", inv))
                  .Append(",\"uptime_s\":").Append(Time.realtimeSinceStartup.ToString("F1", inv))
                  .Append(",\"cpu_s\":").Append(cpu.ToString("F1", inv))
                  .Append(",\"patched\":").Append(_patched).Append(",\"failed\":").Append(_failed).Append(",\"skipped\":").Append(_skipped)
                  .Append(",\"patch_ms\":").Append(_patchMs.ToString("F0", inv))
                  .Append(",\"bench_ns\":[").Append(_benchPlainNs.ToString("F3", inv)).Append(',').Append(_benchPatchedNs.ToString("F3", inv)).Append(']')
                  .Append(",\"calls\":").Append(total)
                  .Append(",\"failures\":[").Append(string.Join(",", Failures.Select(f => "\"" + f.Replace("\\", "\\\\").Replace("\"", "'") + "\""))).Append(']')
                  .Append(",\"counts\":{");
                var first = true;
                for (var row = 1; row < Counts.Length - 1; row++)
                {
                    var c = Counts[row];
                    if (c == 0) continue;
                    if (!first) sb.Append(',');
                    first = false;
                    sb.Append('"').Append((0x06000000 | row).ToString(inv)).Append("\":").Append(c);
                }
                sb.Append("}}\n");
                File.WriteAllText(_path + ".tmp", sb.ToString());
                if (File.Exists(_path)) File.Delete(_path);
                File.Move(_path + ".tmp", _path);
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] census dump failed: " + ex.Message); }
        }
    }
}
