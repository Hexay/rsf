using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.dumpev` extras for the deploy-turrets world check (ScenarioEvents, floats as bits).
    /// GunTrap: `triggeredTime triggerCooldown health in=<n> inhp=<hp,…> loot=<shortname:amount,…>`.
    /// FlameTurret: `turnDir aimDir.xyz lastMovementUpdate nextFireballTime triggeredTime lastServerThink
    /// nextTriggerCheckTime pendingFuel health in=… inhp=… loot=…`. `in`/`inhp`: the TargetTrigger's
    /// entityContents count and their health, by net id.
    /// </summary>
    internal static class ScenarioTurrets
    {
        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static string F<T>(T o, string field) => B((float)AccessTools.Field(typeof(T), field).GetValue(o));

        private static string Contents(TargetTrigger t)
        {
            var ents = t?.entityContents?.Where(e => e != null && e.net != null).OrderBy(e => e.net.ID.Value).ToList();
            var hp = ents?.Select(e => e is BaseCombatEntity c ? B(c.health) : "-") ?? Enumerable.Empty<string>();
            return $"in={ents?.Count ?? 0} inhp={string.Join(",", hp)}";
        }

        private static string Loot(StorageContainer c) =>
            "loot=" + string.Join(",", c.inventory?.itemList.OrderBy(i => i.position).Select(i => $"{i.info.shortname}:{i.amount}") ?? Enumerable.Empty<string>());

        public static string GunTrap(GunTrap g) =>
            $"{F(g, "triggeredTime")} {F(g, "triggerCooldown")} {B(g.health)} {Contents(g.trigger)} {Loot(g)}";

        public static string Flame(FlameTurret t)
        {
            var aim = (Vector3)AccessTools.Field(typeof(FlameTurret), "aimDir").GetValue(t);
            var turn = AccessTools.Field(typeof(FlameTurret), "turnDir").GetValue(t);
            return $"{turn} {B(aim.x)} {B(aim.y)} {B(aim.z)} {F(t, "lastMovementUpdate")} {F(t, "nextFireballTime")} {F(t, "triggeredTime")} "
                + $"{F(t, "lastServerThink")} {F(t, "nextTriggerCheckTime")} {F(t, "pendingFuel")} {B(t.health)} {Contents(t.trigger)} {Loot(t)}";
        }
    }
}
