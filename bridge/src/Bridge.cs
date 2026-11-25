using System;
using System.IO;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Bridge
{
    /// <summary>
    /// Runtime state of the bridge: the host, the hook table and the mods folder. Main thread only.
    /// Mods in <c>HarmonyMods/rsf/mods/*.wasm</c> are reloaded when the folder changes.
    /// </summary>
    internal static unsafe class Bridge
    {
        private const string HarmonyId = "rsf.bridge";
        private const float PollSeconds = 2f;

        public static RsfHost Host { get; private set; }

        private static Harmony _harmony;
        private static HookTable _hooks;
        private static string _modsDir;
        private static string _selfTestResults;
        private static string _loadedSignature;
        private static bool[] _faultReported = new bool[0];
        private static float _nextPoll;

        public static void Start(string nativeDir)
        {
            Host = RsfHost.Load(Path.Combine(nativeDir, InteropSpike.NativeFileName("rsf_host")));
            _modsDir = Path.Combine(nativeDir, "mods");
            _selfTestResults = SelfTest.ResultsPath(nativeDir);
            Directory.CreateDirectory(_modsDir);

            _harmony = new Harmony(HarmonyId);
            _hooks = new HookTable(_harmony);
            _harmony.Patch(AccessTools.Method(typeof(ServerMgr), "Update"),
                postfix: new HarmonyMethod(typeof(GamePatches), nameof(GamePatches.ServerUpdatePostfix)));
            ReloadModsIfChanged();
        }

        /// <summary>
        /// Unpatches and drops mods but keeps the host DLL mapped: wasmtime's process-global trap
        /// handling must not outlive its code (docs/archive/spike/WASM-SPIKE.md).
        /// </summary>
        public static void Stop()
        {
            _harmony?.UnpatchAll(HarmonyId);
            Host?.ModsShutdown();
            Host = null;
        }

        public static void Tick()
        {
            if (Host == null) return;
            if (SelfTest.Enabled)
            {
                Host.DrainCommands(ObserveAndApply);
                SelfTest.Tick(_hooks.Patched, _selfTestResults);
            }
            else Host.DrainCommands(CommandApplier.Apply);
            if (Time.realtimeSinceStartup < _nextPoll) return;
            _nextPoll = Time.realtimeSinceStartup + PollSeconds;
            ReportFaults();
            ReloadModsIfChanged();
            _hooks.Apply(Host.ModsHooks());
        }

        private static void ObserveAndApply(CommandRepr c, string text)
        {
            SelfTest.Observe(c, text);
            CommandApplier.Apply(c, text);
        }

        private static void ReloadModsIfChanged()
        {
            var files = Directory.GetFiles(_modsDir, "*.wasm").OrderBy(f => f, StringComparer.Ordinal).ToArray();
            var signature = string.Join("|", files.Select(f => { var i = new FileInfo(f); return i.Name + ":" + i.Length + ":" + i.LastWriteTimeUtc.Ticks; }));
            if (signature == _loadedSignature) return;

            Host.ModsShutdown();
            var allLoaded = true;
            foreach (var file in files)
            {
                var index = Host.LoadMod(file);
                if (index < 0)
                {
                    allLoaded = false;
                    Debug.LogError("[rsf] mod load failed: " + Host.LastErrorText());
                }
                else Debug.Log("[rsf] loaded mod " + Path.GetFileName(file) + " as #" + index);
            }
            // A half-written file fails to compile; leaving the signature unset retries next poll.
            _loadedSignature = allLoaded ? signature : null;
            _faultReported = new bool[files.Length];
            _hooks.Apply(Host.ModsHooks());
            Debug.Log("[rsf] " + files.Length + " mod(s), hooks 0x" + _hooks.Patched.ToString("x"));
        }

        private static void ReportFaults()
        {
            for (var i = 0; i < _faultReported.Length; i++)
            {
                if (_faultReported[i] || Host.ModFaulted((uint)i) != 1) continue;
                _faultReported[i] = true;
                Debug.LogError("[rsf] mod #" + i + " faulted and is disabled until reloaded: " + Host.LastErrorText());
            }
        }
    }
}
