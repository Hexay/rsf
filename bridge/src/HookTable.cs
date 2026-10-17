using System;
using System.Reflection;
using HarmonyLib;

namespace Rsf.Bridge
{
    /// <summary>
    /// Maps hook bits (mirroring <c>HOOK_*</c> in <c>crates/rsf-host/src/mods/runtime.rs</c>) to
    /// game methods, and keeps the patched set equal to what loaded mods subscribe to.
    /// </summary>
    internal sealed class HookTable
    {
        public const uint PlayerConnected = 1u << 0;
        public const uint EntitySpawned = 1u << 1;
        public const uint EntityTakeDamage = 1u << 2;

        private sealed class Entry
        {
            public uint Bit;
            public MethodBase Original;
            public HarmonyMethod Patch;
            public HarmonyPatchType Kind;
        }

        private readonly Harmony _harmony;
        private readonly Entry[] _entries;
        private uint _patched;

        public HookTable(Harmony harmony)
        {
            _harmony = harmony;
            _entries = new[]
            {
                Postfix(PlayerConnected, AccessTools.Method(typeof(BasePlayer), nameof(BasePlayer.PlayerInit), new[] { typeof(Network.Connection) }), nameof(GamePatches.PlayerInitPostfix)),
                Postfix(EntitySpawned, AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)), nameof(GamePatches.SpawnPostfix)),
                Prefix(EntityTakeDamage, AccessTools.Method(typeof(BaseCombatEntity), nameof(BaseCombatEntity.Hurt), new[] { typeof(HitInfo) }), nameof(GamePatches.HurtPrefix)),
            };
        }

        public uint Patched => _patched;

        /// <summary>Patches newly wanted hooks and unpatches ones no mod wants any more.</summary>
        public void Apply(uint wanted)
        {
            foreach (var e in _entries)
            {
                var want = (wanted & e.Bit) != 0;
                var have = (_patched & e.Bit) != 0;
                if (want == have) continue;
                if (e.Original == null) throw new MissingMethodException("hook target for bit " + e.Bit + " not found on this build");

                if (want)
                {
                    if (e.Kind == HarmonyPatchType.Prefix) _harmony.Patch(e.Original, prefix: e.Patch);
                    else _harmony.Patch(e.Original, postfix: e.Patch);
                    _patched |= e.Bit;
                }
                else
                {
                    _harmony.Unpatch(e.Original, e.Kind, _harmony.Id);
                    _patched &= ~e.Bit;
                }
            }
        }

        private static Entry Prefix(uint bit, MethodBase original, string patch) =>
            new Entry { Bit = bit, Original = original, Patch = new HarmonyMethod(typeof(GamePatches), patch), Kind = HarmonyPatchType.Prefix };

        private static Entry Postfix(uint bit, MethodBase original, string patch) =>
            new Entry { Bit = bit, Original = original, Patch = new HarmonyMethod(typeof(GamePatches), patch), Kind = HarmonyPatchType.Postfix };
    }
}
