using System;
using System.Collections.Generic;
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
    /// Patching side of <see cref="ProbeTap"/>: `RSF_PROBES` at load, and `rsf.probes &lt;file&gt;`
    /// re-arming the running server (docs/net/PROBES.md § Re-arming).
    /// </summary>
    internal static partial class ProbeTap
    {
        private static readonly HarmonyMethod PrefixHm = new HarmonyMethod(typeof(ProbeTap), nameof(Prefix));
        private static readonly HarmonyMethod FinHm = new HarmonyMethod(typeof(ProbeTap), nameof(Finalizer));
        private static readonly HarmonyMethod FinRetHm = new HarmonyMethod(typeof(ProbeTap), nameof(FinalizerRet));        private static readonly List<(MethodBase M, HarmonyMethod Fin)> Patched = new List<(MethodBase, HarmonyMethod)>();
        private static Harmony _harmony;
        private static string _dir;

        public static void Arm(Harmony harmony, string dir)
        {
            _harmony = harmony;
            _dir = dir;
            var path = Environment.GetEnvironmentVariable("RSF_PROBES");
            if (string.IsNullOrEmpty(path)) return;
            List<ProbeSpec> specs;
            try { specs = ProbeConfig.Load(path); }
            catch (Exception ex) { Debug.LogError($"[rsf-tap] probes: {path}: {ex.Message}"); return; }
            _mainThread = Thread.CurrentThread.ManagedThreadId;
            Open(FileMode.Create);
            if (Environment.GetEnvironmentVariable("RSF_TAP_NAV") == "1") NavTap.Patch(harmony);
            if (SingletonComponent<ServerMgr>.Instance != null)
            {
                Debug.Log($"[rsf-tap] probes: {PatchAll(specs)} methods patched from {path}");
                return;
            }
            // Patching JITs the target, which can run type initializers: at mod load FileStorage's
            // would open sv.files under the default identity (+server.identity isn't applied yet)
            // and the save load fails. So the boot's probes are patched after Bootstrap.Init_Config.
            _deferred = (specs, path);
            harmony.Patch(AccessTools.Method(typeof(Bootstrap), nameof(Bootstrap.Init_Config)),
                postfix: new HarmonyMethod(typeof(ProbeTap), nameof(ArmDeferred)));
            Debug.Log($"[rsf-tap] probes: {specs.Count} specs from {path}, patched after Bootstrap.Init_Config");
        }

        private static (List<ProbeSpec> Specs, string Path)? _deferred;

        private static void ArmDeferred()
        {
            if (_deferred == null) return;
            var (specs, path) = _deferred.Value;
            _deferred = null;
            _mainThread = Thread.CurrentThread.ManagedThreadId;
            try { Debug.Log($"[rsf-tap] probes: {PatchAll(specs)} methods patched from {path} (after Init_Config)"); }
            catch (Exception ex) { Debug.LogError("[rsf-tap] probes: deferred patch failed: " + ex); }
        }

        /// Swaps the probe patches for `path`'s on the live server; probe.jsonl is appended to (seq
        /// keeps counting, botfarm's slice offsets stay valid) after an `rsf.probes` marker record.
        /// A bad config leaves the current probes armed.
        public static string Rearm(string path)
        {
            if (_harmony == null) return "rsf.probes: tap not loaded";
            List<ProbeSpec> specs;
            try { specs = ProbeConfig.Load(path); }
            catch (Exception ex) { return $"rsf.probes: {path}: {ex.Message} (kept the current probes)"; }
            var old = Patched.Count;
            foreach (var (m, fin) in Patched)
            {
                try
                {
                    _harmony.Unpatch(m, PrefixHm.method);
                    _harmony.Unpatch(m, fin.method);
                }
                catch (Exception ex) { Debug.LogWarning($"[rsf-tap] probe unpatch {m.DeclaringType?.Name}.{m.Name}: {ex.Message}"); }
            }
            Patched.Clear();
            // Calls in flight keep their old Bound and Flight; _depth stays so their records nest.
            Bounds.Clear();
            _mainThread = Thread.CurrentThread.ManagedThreadId;
            if (_out == null) Open(FileMode.Append);
            NewWindow();
            Raw("rsf.probes", sb => { sb.Append("\"file\":"); ProbeValue.Str(sb, path); });
            var n = PatchAll(specs);
            var msg = $"rsf.probes: unpatched {old}, patched {n} methods from {path}";
            Debug.Log("[rsf-tap] " + msg);
            return msg;
        }

        private static void Open(FileMode mode)
        {
            lock (Gate)
                _out = new StreamWriter(new FileStream(Path.Combine(_dir, "probe.jsonl"), mode, FileAccess.Write, FileShare.Read), new UTF8Encoding(false), 1 << 16);
        }

        /// `Outer.Inner` names a nested type too (`AutoTurret.UpdateAutoTurretScanQueue`: reflection's `Outer+Inner`).
        private static Type TypeOf(string name)
        {
            var type = TypeIndex.Find(name);
            for (var dot = name.LastIndexOf('.'); type == null && dot > 0; dot = name.LastIndexOf('.', dot - 1))
            {
                name = name.Substring(0, dot) + "+" + name.Substring(dot + 1);
                type = TypeIndex.Find(name);
            }
            return type;
        }

        private static int PatchAll(List<ProbeSpec> specs)
        {
            foreach (var spec in specs)
            {
                var dot = spec.Fn.LastIndexOf('.');
                var type = TypeOf(spec.Fn.Substring(0, dot));
                var name = spec.Fn.Substring(dot + 1);
                var declared = type == null ? new List<MethodInfo>()
                    : AccessTools.GetDeclaredMethods(type).Where(m => m.Name == name && !m.IsGenericMethodDefinition).ToList();
                var methods = declared.Where(m => !m.IsAbstract).ToList();
                if (declared.Count == 0) Debug.LogWarning("[rsf-tap] probe fn missing: " + spec.Fn);
                var targets = methods.Select(m => (spec.Fn, m)).ToList();
                // an abstract base (FSMSlowTransitionBase.EvaluateAtInterval) still names its overrides
                if (spec.Overrides && type != null) targets.AddRange(ProbeTargets.Overrides(type, declared));
                var budget = new Budget { Cap = spec.Cap, Max = spec.Max, Last = spec.Changes ? new Dictionary<ulong, string>() : null };
                var vector = VectorSpec.Bind(spec);
                foreach (var (fn, m) in targets)
                {
                    if (Bounds.ContainsKey(m)) continue;
                    try
                    {
                        Bounds[m] = Bind(spec, fn, m, budget, vector);
                        var fin = spec.Ret && m.ReturnType != typeof(void) ? FinRetHm : FinHm;
                        foreach (var (_, i) in Bounds[m].Outs) _harmony.Patch(m, finalizer: OutHms[i]);
                        _harmony.Patch(m, prefix: PrefixHm, finalizer: fin);
                        Patched.Add((m, fin));
                    }
                    catch (Exception ex) { Debug.LogWarning($"[rsf-tap] probe {spec.Fn} not patched: {ex.Message}"); }
                }
            }
            var flights = Bounds.Values.Where(b => b.WithinFn != null).Select(b => b.WithinFn).Distinct().ToDictionary(f => f, f => new Flight());
            foreach (var b in Bounds.Values)
            {
                if (b.WithinFn != null) b.Within = flights[b.WithinFn];
                if (flights.TryGetValue(b.SpecFn, out var own)) b.Own = own;
            }
            foreach (var f in flights.Keys.Where(f => !Bounds.Values.Any(b => b.SpecFn == f)))
                Debug.LogWarning("[rsf-tap] probe within an unprobed fn (never records): " + f);
            return Patched.Count;
        }
    }
}
