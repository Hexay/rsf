using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.dumpplayer`: the player world check's dump (docs/server/NPCS.md § Player world check), clock
    /// fields raw so a wrong domain shows: `[rsf-tap] plw t <Time.time> <realtimeSinceStartup>
    /// <unscaledTime>`, then per tagged live BasePlayer `plw <tag> P <playerFlags> <sleepStartTime>
    /// <lastWoundedStartTime> <lastFallTime|- (no ServerFall flag)>` and per tagged AttackEntity
    /// `plw <tag> A <nextAttackTime> <nextReloadTime|-> <startReloadTime|->` (floats as bits).
    /// </summary>
    internal static class ScenarioPlayers
    {
        private static readonly System.Reflection.FieldInfo SleepStart = AccessTools.Field(typeof(BasePlayer), "sleepStartTime");
        private static readonly System.Reflection.FieldInfo WoundStart = AccessTools.Field(typeof(BasePlayer), "lastWoundedStartTime");
        private static readonly System.Reflection.FieldInfo FallTime = AccessTools.Field(typeof(BasePlayer), "lastFallTime");
        private static readonly System.Reflection.FieldInfo NextAttack = AccessTools.Field(typeof(AttackEntity), "nextAttackTime");
        private static readonly System.Reflection.FieldInfo NextReload = AccessTools.Field(typeof(BaseProjectile), "nextReloadTime");
        private static readonly System.Reflection.FieldInfo StartReload = AccessTools.Field(typeof(BaseProjectile), "startReloadTime");

        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("dumpplayer", "", Dump));
        }

        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static string E(System.Reflection.FieldInfo fi, object o) => B((float)(EncryptedValue<float>)fi.GetValue(o));

        private static void Dump(ConsoleSystem.Arg arg)
        {
            // game code's realtime/unscaledTime are rewritten to DetClock's in a det run; this file isn't
            var det = DetClock.StartFrame >= 0;
            Debug.Log($"[rsf-tap] plw t {B(Time.time)} {B(det ? DetClock.Realtime() : Time.realtimeSinceStartup)} {B(det ? DetClock.Realtime() : Time.unscaledTime)}");
            var n = 0;
            foreach (var kv in Scenario.Tags.OrderBy(k => k.Key, StringComparer.Ordinal).Where(k => k.Value != null && !k.Value.IsDestroyed))
            {
                if (kv.Value is BasePlayer p)
                {
                    var fall = p.HasPlayerFlag(BasePlayer.PlayerFlags.ServerFall) ? B((float)FallTime.GetValue(p)) : "-";
                    Debug.Log($"[rsf-tap] plw {kv.Key} P {(int)p.playerFlags} {B((float)SleepStart.GetValue(p))} {B((float)WoundStart.GetValue(p))} {fall}");
                }
                else if (kv.Value is AttackEntity a)
                {
                    var gun = a as BaseProjectile;
                    var reload = gun == null ? "- -" : $"{E(NextReload, gun)} {E(StartReload, gun)}";
                    Debug.Log($"[rsf-tap] plw {kv.Key} A {E(NextAttack, a)} {reload}");
                }
                else continue;
                n++;
            }
            arg.ReplyWith($"rsf.dumpplayer {n}");
        }
    }
}
