using System;
using System.IO;
using HarmonyLib;
using Network;
using Network.Relay;
using UnityEngine;
using RakServer = Facepunch.Network.Raknet.Server;

namespace Rsf.Tap
{
    /// <summary>
    /// Entry point; inert unless RSF_TAP=1. Records every game packet the RakNet server sends and
    /// receives, pre-encryption, to HarmonyMods/rsf-tap/tap.jsonl. See docs/net/TAP.md.
    /// Patch points (build 25902425, out/decomp/25902425/src/Facepunch.Raknet/Facepunch.Network.Raknet/Server.cs):
    /// ProcessWrite(NetWrite) :282 runs for Send and SendImmediate before Encrypt (EncryptCopy, BaseNetwork.cs:559);
    /// ProcessRead(NetRead) :200 runs after Decrypt (BaseNetwork.cs:224-245), before ServerMgr.OnNetworkMessage.
    /// </summary>
    public sealed class TapMod : IHarmonyModHooks
    {
        private const string HarmonyId = "dev.rsf.tap";
        private static Harmony _harmony;
        private static TapWriter _tap;
        private static CoverageLog _coverage;
        private static bool _started;
        private static float _stopAt = -1f;
        private static float _nextFlush;
        private static string _dir;

        public void OnLoaded(OnHarmonyModLoadedArgs args)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP") != "1") return;
            try
            {
                // HarmonyLoader loads from a byte array, so Assembly.Location is empty; cwd is the server root.
                _dir = Path.Combine(Directory.GetCurrentDirectory(), "HarmonyMods", "rsf-tap");
                Directory.CreateDirectory(_dir);
                _tap = new TapWriter(Path.Combine(_dir, "tap.jsonl"), EnvLong("RSF_TAP_MAX_MB", 256) << 20);
                _harmony = new Harmony(HarmonyId);
                var self = typeof(TapMod);
                _harmony.Patch(AccessTools.Method(typeof(RakServer), "ProcessWrite", new[] { typeof(NetWrite) }),
                    prefix: new HarmonyMethod(self, nameof(WritePrefix)));
                foreach (var send in new[] { nameof(NetWrite.Send), nameof(NetWrite.SendImmediate) })
                    _harmony.Patch(AccessTools.Method(typeof(NetWrite), send, new[] { typeof(SendInfo) }),
                        prefix: new HarmonyMethod(self, nameof(SendPrefix)));
                // Their thread-pool sends (ordered: false) are waited for in the frame: see TapWriter.Stamp.
                foreach (var pass in new[] { "SendEntityUpdates", "SendEntitySnapshots", "OcclusionSendUpdates" })
                    foreach (var m in AccessTools.GetDeclaredMethods(typeof(BasePlayer)))
                        if (m.Name == pass && m.IsStatic)
                            _harmony.Patch(m, prefix: new HarmonyMethod(self, nameof(MainFramePrefix)));
                _harmony.Patch(AccessTools.Method(typeof(RakServer), "ProcessRead", new[] { typeof(NetRead) }),
                    prefix: new HarmonyMethod(self, nameof(ReadPrefix)));
                _harmony.Patch(AccessTools.Method(typeof(ServerMgr), "Update"),
                    postfix: new HarmonyMethod(self, nameof(UpdatePostfix)));
                if (Environment.GetEnvironmentVariable("RSF_TAP_RELAY") == "1")
                    _harmony.Patch(AccessTools.Method(typeof(RustRelay), nameof(RustRelay.EnqueuePacket)),
                        prefix: new HarmonyMethod(self, nameof(RelayEnqueuePrefix)));
                if (Environment.GetEnvironmentVariable("RSF_TAP_RAND") != "0") RandTap.Arm(_harmony, _dir);
                ProbeTap.Arm(_harmony, _dir);
                if (Environment.GetEnvironmentVariable("RSF_TAP_SPAWNS") != "0") SpawnTap.Arm(_harmony, _tap);
                WatchTap.Arm(_dir);
                if (Environment.GetEnvironmentVariable("RSF_TAP_COVERAGE") != "0")
                {
                    _coverage = new CoverageLog(Path.Combine(_dir, "coverage.jsonl"));
                    CoverageHooks.Arm(_harmony, _coverage);
                }
                LoopbackAuth.Arm(_harmony);
                Commands.Arm(_harmony, _tap);
                Scenario.Arm();
                DetMode.Arm(_harmony, _dir);
                CarShapesTap.Arm(_harmony, _dir);
                TowJointTap.Arm(_harmony, _dir);
                ConstraintIdsTap.Arm(_harmony, _dir);
                SolverDumpTap.Arm();
                BodyStepTap.Arm(_harmony, _dir);
                VehicleStepTap.Arm(_harmony, _dir);
                PxCensusTap.Arm(_harmony, _dir);
                OcclusionTap.Arm(_harmony);
                // Last: it patches every Assembly-CSharp method, the hooks above included.
                CensusTap.Arm(_harmony, _dir);
                Debug.Log("[rsf-tap] armed -> " + _dir);
            }
            catch (Exception ex) { Debug.LogError("[rsf-tap] load failed: " + ex); }
        }

        public void OnUnloaded(OnHarmonyModUnloadedArgs args)
        {
            try
            {
                _harmony?.UnpatchAll(HarmonyId);
                _tap?.Close();
                _coverage?.Close();
                RandTap.Close();
                ProbeTap.Close();
                WatchTap.Close();
                CensusTap.Dump();
            }
            catch (Exception ex) { Debug.LogError("[rsf-tap] unload failed: " + ex); }
        }

        private static void WritePrefix(NetWrite write)
        {
            try { _tap?.Out(write); }
            catch (Exception ex) { _tap?.Fail(ex); }
        }

        private static void SendPrefix(NetWrite __instance)
        {
            try { _tap?.Stamp(__instance); }
            catch (Exception ex) { _tap?.Fail(ex); }
        }

        private static void MainFramePrefix()
        {
            try { _tap?.MainFrame(); }
            catch (Exception ex) { _tap?.Fail(ex); }
        }

        private static void ReadPrefix(NetRead read)
        {
            if (InputLock.Withheld) return;
            try { _tap?.In(read); }
            catch (Exception ex) { _tap?.Fail(ex); }
        }

        /// The fake spectator's packets are already in the tap; skipping the relay queue keeps its
        /// send thread from failing over (no relay URL), which would kill the fake player.
        private static bool RelayEnqueuePrefix() => false;

        private static void UpdatePostfix()
        {
            try
            {
                if (_tap == null) return;
                DetMode.Frame();
                Scenario.Frame();
                WatchTap.Frame();
                CensusTap.Tick();
                if (!_started && Rust.Application.isServerStarted && !Rust.Application.isLoading)
                {
                    _started = true;
                    var seconds = EnvLong("RSF_TAP_SECONDS", 120);
                    _stopAt = Time.realtimeSinceStartup + seconds;
                    if (RustRelay.HasActiveFakeConnection) RespawnFakePlayer();
                    RandTap.Calibrate();
                    File.WriteAllText(Path.Combine(_dir, "relay-status.txt"), RustRelay.GetStatusReport() + RustRelayFakePlayer.GetStatusReport());
                    Debug.Log($"[rsf-tap] server started; capturing {seconds}s, relay enabled={RustRelay.Config.Enabled} fake={RustRelay.HasActiveFakeConnection}");
                }
                if (Time.realtimeSinceStartup >= _nextFlush)
                {
                    _nextFlush = Time.realtimeSinceStartup + 1f;
                    FlushStreams();
                    // Refreshed every second: a stop-file run kills the server before the close below.
                    if (_coverage != null) File.WriteAllText(Path.Combine(_dir, "coverage-done.json"), _coverage.Summary());
                    if (ProbeTap.Armed) File.WriteAllText(Path.Combine(_dir, "probe-done.json"), ProbeTap.Summary());
                }
                if (_stopAt > 0 && Time.realtimeSinceStartup >= _stopAt)
                {
                    _stopAt = -1f;
                    var summary = _tap.Close();
                    var rand = RandTap.Close();
                    var coverage = _coverage?.Close() ?? "{}";
                    File.WriteAllText(Path.Combine(_dir, "rand-done.json"), rand);
                    if (ProbeTap.Armed) File.WriteAllText(Path.Combine(_dir, "probe-done.json"), ProbeTap.Close());
                    WatchTap.Close();
                    File.WriteAllText(Path.Combine(_dir, "coverage-done.json"), coverage);
                    File.WriteAllText(Path.Combine(_dir, "done.json"), summary);
                    Debug.Log("[rsf-tap] done: " + summary + " rand " + rand + " coverage " + coverage);
                }
            }
            catch (Exception ex) { Debug.LogError("[rsf-tap] update failed: " + ex); }
        }

        /// The fake player is first created in ServerMgr.Initialize (ServerMgr.cs:665), before
        /// Net.sv is connected, so its GroupEnter packets are dropped (OnEnterVisibility, :1918-1927).
        /// Re-creating it now replays the join: GroupEnter per group, then the snapshot as Entities.
        private static void RespawnFakePlayer()
        {
            RustRelayFakePlayer.Shutdown();
            RustRelayFakePlayer.SyncWithConfig();
            Debug.Log("[rsf-tap] fake player re-created on the live server");
        }

        /// Flushes every live stream (tap, coverage, rand, probe, watch) to disk now.
        internal static void FlushStreams()
        {
            _tap?.Flush();
            _coverage?.Flush();
            RandTap.Flush();
            ProbeTap.Flush();
            WatchTap.Flush();
        }

        /// Closes the capture on the next frame (RSF_DETERMINISM's frame-count end).
        internal static void StopSoon() => _stopAt = 1e-6f;

        private static long EnvLong(string name, long fallback) =>
            long.TryParse(Environment.GetEnvironmentVariable(name), out var v) && v > 0 ? v : fallback;
    }
}
