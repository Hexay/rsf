using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// `rsf.dumpio`: the tagged entities' state for the IO world check (docs/net/PROBES.md § World check).
    internal static class ScenarioIo
    {
        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        private static string Hex(Vector3 v) => $"0x{Bits(v.x):x8} 0x{Bits(v.y):x8} 0x{Bits(v.z):x8}";

        /// `[rsf-tap] ent <tag> <type> <pos> <rot xyzw> <health|-> <eyes|-> <userID|->` (bits), or
        /// `[rsf-tap] ent <tag> gone`.
        private static void DumpEnt(string tag, BaseEntity e)
        {
            if (e == null || e.IsDestroyed) { Debug.Log($"[rsf-tap] ent {tag} gone"); return; }
            var r = e.transform.rotation;
            var health = e is BaseCombatEntity c ? $"0x{Bits(c.health):x8}" : "-";
            var p = e as BasePlayer;
            var eyes = p != null && p.eyes != null ? Hex(p.eyes.position) : "- - -";
            Debug.Log($"[rsf-tap] ent {tag} {e.GetType().Name} {Hex(e.transform.position)} 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8} {health} {eyes} {(p != null ? p.userID.ToString() : "-")}");
        }

        /// `[rsf-tap] turret <tag> <aimDir x y z bits> <target net id> <totalAmmo> <magazine contents>`.
        private static void DumpTurret(string tag, AutoTurret t)
        {
            var total = AccessTools.Field(typeof(AutoTurret), "totalAmmo");
            var gun = t.GetAttachedWeapon();
            var target = t.target == null ? 0UL : t.target.net.ID.Value;
            var a = t.aimDir;
            var want = (Vector3)AccessTools.Field(typeof(AutoTurret), "targetAimDir").GetValue(t);
            var r = t.transform.rotation;
            Debug.Log($"[rsf-tap] turret {tag} 0x{Bits(a.x):x8} 0x{Bits(a.y):x8} 0x{Bits(a.z):x8} {target} {total.GetValue(t)} {(gun == null ? -1 : gun.primaryMagazine.contents)}"
                + $" want 0x{Bits(want.x):x8} 0x{Bits(want.y):x8} 0x{Bits(want.z):x8} rot 0x{Bits(r.x):x8} 0x{Bits(r.y):x8} 0x{Bits(r.z):x8} 0x{Bits(r.w):x8}");
        }

        /// One `[rsf-tap] io <tag> <type> <currentEnergy> <flags> <rustWattSeconds bits>` line per live
        /// tagged IO entity.
        public static void Dump(ConsoleSystem.Arg arg)
        {
            var n = 0;
            var energy = AccessTools.Field(typeof(IOEntity), "currentEnergy");
            foreach (var kv in Scenario.Tags.OrderBy(k => k.Key, StringComparer.Ordinal))
            {
                DumpEnt(kv.Key, kv.Value);
                if (!(kv.Value is IOEntity io) || io.IsDestroyed) continue;
                var charge = io is ElectricBattery b ? b.rustWattSeconds : 0f;
                Debug.Log($"[rsf-tap] io {kv.Key} {io.GetType().Name} {energy.GetValue(io)} {(int)io.flags} 0x{Bits(charge):x8}");
                if (io is AutoTurret t) DumpTurret(kv.Key, t);
                n++;
            }
            arg.ReplyWith($"rsf.dumpio {n}");
        }
    }
}
