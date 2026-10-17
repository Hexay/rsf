using System;
using System.IO;
using UnityEngine;

namespace Rsf.Bridge
{
    /// <summary>
    /// Entry point. HarmonyLoader instantiates every IHarmonyModHooks in the assembly and calls
    /// OnLoaded at BeforeSceneLoad. It loads every *.dll in HarmonyMods/ as a managed assembly
    /// via Cecil, so native files live in HarmonyMods/rsf/, never at the top level.
    /// </summary>
    public sealed class RsfMod : IHarmonyModHooks
    {
        public void OnLoaded(OnHarmonyModLoadedArgs args)
        {
            try
            {
                var nativeDir = Path.Combine(ModDirectory(), "rsf");
                if (Environment.GetEnvironmentVariable("RSF_SPIKE") == "1")
                {
                    var results = Path.Combine(nativeDir, "spike-results.json");
                    var primary = Path.Combine(nativeDir, InteropSpike.NativeFileName("rsf_host"));
                    var report = new SpikeReport();
                    try
                    {
                        InteropSpike.Run(report, primary, nativeDir);
                        WasmSpike.Run(report, primary, WasmSpike.ModPath(nativeDir));
                    }
                    catch (Exception ex)
                    {
                        report.Put("error", ex.ToString());
                    }
                    report.Write(results);
                    Debug.Log("[rsf] spike wrote " + results);
                    return;
                }
                Bridge.Start(nativeDir);
                Debug.Log("[rsf] loaded");
            }
            catch (Exception ex)
            {
                // Never take the server down from the bridge.
                Debug.LogError("[rsf] load failed: " + ex);
            }
        }

        public void OnUnloaded(OnHarmonyModUnloadedArgs args)
        {
            try { Bridge.Stop(); }
            catch (Exception ex) { Debug.LogError("[rsf] unload failed: " + ex); }
            Debug.Log("[rsf] unloaded");
        }

        /// <summary>HarmonyLoader loads from a byte array, so Assembly.Location is empty; the server's working directory is its root.</summary>
        private static string ModDirectory() => Path.Combine(Directory.GetCurrentDirectory(), "HarmonyMods");
    }
}
