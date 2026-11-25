using System;
using System.IO;
using Rust;
using UnityEngine;

namespace Rsf.Bridge
{
    /// <summary>
    /// In-server end-to-end check of the hook layer against <c>mods/hello</c>, enabled by
    /// <c>RSF_SELFTEST=1</c>. Exercises the real Harmony patches on Spawn and Hurt and the
    /// PlayerInit patch body; a real client join is the only way to cover the PlayerInit patch
    /// itself. See docs/archive/spike/HOOKS-SELFTEST.md.
    /// </summary>
    internal static class SelfTest
    {
        private const string Box = "assets/prefabs/deployable/woodenbox/woodbox_deployed.prefab";
        private const float SettleSeconds = 5f;
        private const float ObserveSeconds = 3f;

        public static readonly bool Enabled = Environment.GetEnvironmentVariable("RSF_SELFTEST") == "1";

        private enum Phase { Waiting, Observing, Done }

        private static Phase _phase;
        private static float _at = -1f;
        private static SpikeReport _report;
        private static BaseEntity _victim, _attacker;
        private static int _boxLogs, _chats, _spawnCommands;

        /// <summary>Called for every command the bridge applies while the test runs.</summary>
        public static void Observe(CommandRepr c, string text)
        {
            if (c.Kind == CommandRepr.Log && text.Contains("box")) _boxLogs++;
            if (c.Kind == CommandRepr.ChatTo) _chats++;
            if (c.Kind == CommandRepr.SpawnEntity) _spawnCommands++;
        }

        public static void Tick(uint patchedHooks, string resultsPath)
        {
            var now = Time.realtimeSinceStartup;
            if (_at < 0) _at = now + SettleSeconds;
            if (_phase == Phase.Done || now < _at) return;

            if (_phase == Phase.Waiting)
            {
                _report = new SpikeReport();
                try { Act(patchedHooks); }
                catch (Exception ex) { _report.Put("error", ex.ToString()); }
                _phase = Phase.Observing;
                _at = now + ObserveSeconds;
                return;
            }

            _report.Put("boxSpawnLogs", _boxLogs);
            _report.Put("connectChatCommands", _chats);
            _report.Put("connectSpawnCommands", _spawnCommands);
            Cleanup();
            _report.Write(resultsPath);
            Debug.Log("[rsf] selftest wrote " + resultsPath);
            _phase = Phase.Done;
        }

        private static void Act(uint patchedHooks)
        {
            _report.Put("hooksPatched", "0x" + patchedHooks.ToString("x"));

            _victim = SpawnBox(new Vector3(0f, 1000f, 0f));
            _attacker = SpawnBox(new Vector3(5f, 1000f, 0f));
            var combat = _victim as BaseCombatEntity;
            _report.Put("victimIsCombatEntity", combat != null);
            if (combat == null) return;

            var h0 = combat.health;
            combat.Hurt(10f, DamageType.Generic, null, useProtection: false);
            var h1 = combat.health;
            combat.Hurt(10f, DamageType.Generic, _attacker, useProtection: false);
            var h2 = combat.health;
            _report.Put("healthStart", (double)h0);
            _report.Put("envDamageCancelled", h1 == h0);
            _report.Put("pvpDamageTaken", (double)(h1 - h2));
            _report.Put("pvpDamageHalved", Math.Abs(h1 - h2 - 5f) < 0.01f);

            // Drives the PlayerInit patch body with a synthetic connection; no player exists, so the chat is a no-op.
            GamePatches.PlayerInitPostfix(new Network.Connection { userid = 76561198000000001, username = "selftest" });
        }

        private static BaseEntity SpawnBox(Vector3 pos)
        {
            var entity = GameManager.server.CreateEntity(Box, pos);
            if (entity != null) entity.Spawn();
            return entity;
        }

        private static void Cleanup()
        {
            if (_victim != null) _victim.Kill();
            if (_attacker != null) _attacker.Kill();
        }

        public static string ResultsPath(string nativeDir) => Path.Combine(nativeDir, "selftest-results.json");
    }
}
