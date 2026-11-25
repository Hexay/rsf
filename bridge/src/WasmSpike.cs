using System;
using System.Diagnostics;
using System.IO;

namespace Rsf.Bridge
{
    /// <summary>
    /// C# → Rust host → wasm mod round trips inside the server: load cost, per-hook cost, command
    /// drain, trap and runaway containment, reload. Drives <c>mods/hello</c>. See docs/archive/spike/WASM-SPIKE.md.
    /// </summary>
    internal static unsafe class WasmSpike
    {
        private const ulong SteamId = 76561198000000001;
        private const int DamageCalls = 200_000;
        private const int ConnectCalls = 50_000;

        public static void Run(SpikeReport report, string primary, string modPath)
        {
            using (var host = RsfHost.Load(primary))
            {
                var sw = Stopwatch.StartNew();
                var index = host.LoadMod(modPath);
                report.Put("wasmMsFirstLoad", sw.Elapsed.TotalMilliseconds);
                report.Put("wasmLoadIndex", index < 0 ? host.LastErrorText() : (object)index);
                if (index < 0) return;

                MeasureDamage(host, report);
                MeasureConnect(host, report);
                MeasureContainment(host, report, modPath);
            }
            report.Put("wasmShutdownClean", true);
        }

        private static void MeasureDamage(RsfHost host, SpikeReport report)
        {
            var dispatch = host.OnEntityTakeDamage;
            DamageOutcomeRepr outcome;
            dispatch(1, 0, 0, 10f, &outcome);
            report.Put("wasmDamageEnvCancelled", outcome.Cancelled == 1);
            dispatch(1, 2, 1, 10f, &outcome);
            report.Put("wasmDamagePvpScale", (double)outcome.Scale);

            report.Put("wasmNsDamageHook", InteropSpike.Median(() =>
            {
                DamageOutcomeRepr o;
                long s = 0;
                for (var i = 0; i < DamageCalls; i++) { dispatch((ulong)i, 2, 1, 10f, &o); s += (long)o.Scale; }
                return s;
            }, DamageCalls));
        }

        private static void MeasureConnect(RsfHost host, SpikeReport report)
        {
            string chat = null;
            var commands = 0;
            host.PlayerConnected(SteamId, "alice");
            host.DrainCommands((c, text) =>
            {
                commands++;
                if (c.Kind == CommandRepr.ChatTo && c.Target == SteamId) chat = text;
            });
            report.Put("wasmConnectCommands", commands);
            report.Put("wasmConnectChat", chat ?? "<none>");

            Action<CommandRepr, string> sink = (c, text) => { };
            report.Put("wasmNsConnectHookWithDrain", InteropSpike.Median(() =>
            {
                for (var i = 0; i < ConnectCalls; i++) { host.PlayerConnected(SteamId, "alice"); host.DrainCommands(sink); }
                return 0;
            }, ConnectCalls));
        }

        private static void MeasureContainment(RsfHost host, SpikeReport report, string modPath)
        {
            host.PlayerConnected(SteamId, "boom");
            report.Put("wasmTrapFaulted", host.ModFaulted(0) == 1);
            report.Put("wasmTrapReason", FirstLine(host.LastErrorText()));
            report.Put("wasmAliveAfterTrap", host.Add(2, 2) == 4);

            var sw = Stopwatch.StartNew();
            host.ModsShutdown();
            var index = host.LoadMod(modPath);
            report.Put("wasmMsReload", sw.Elapsed.TotalMilliseconds);
            report.Put("wasmReloadHealthy", index == 0 && host.ModFaulted(0) == 0);

            sw.Restart();
            host.PlayerConnected(SteamId, "spin");
            report.Put("wasmMsRunawayInterrupted", sw.Elapsed.TotalMilliseconds);
            report.Put("wasmRunawayFaulted", host.ModFaulted(0) == 1);
            report.Put("wasmRunawayReason", FirstLine(host.LastErrorText()));
        }

        private static string FirstLine(string s)
        {
            var nl = s.IndexOf('\n');
            return nl < 0 ? s : s.Substring(0, nl);
        }

        internal static string ModPath(string nativeDir) => Path.Combine(nativeDir, "mods", "rsf_mod_hello.wasm");
    }
}
