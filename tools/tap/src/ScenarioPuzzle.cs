using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// `rsf.dumpev`'s counting radiation-reset puzzles, after the entity lines (docs/server/EVENTS.md § Puzzles):
    /// `ev <owner netid> PuzzleReset lastNormalizedRadiation resetTimeElapsed timeSpentEmptyWithRads
    /// hasPlayerEnteredRange` then, once the zone exists, `active` and per tier (Inner, Outer)
    /// `RadiationAmountOverride radius MinLocalHeight entityContents.Count`.
    internal static class ScenarioPuzzle
    {
        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        private static string X(float f) => $"0x{Bits(f):x8}";

        private static object Get(object o, string field) => AccessTools.Field(o.GetType(), field).GetValue(o);

        private static string Tier(TriggerRadiation t, SphereCollider c) =>
            $"{X(t.RadiationAmountOverride)} {X(c.radius)} {X(t.MinLocalHeight)} {t.entityContents?.Count ?? 0}";

        public static int Dump()
        {
            var n = 0;
            // only while counting (entered, elapsed or radiating): older captures have no such line
            var live = PuzzleReset.AllResets.Where(p => p != null && p.radiationReset && p.GetComponent<BaseEntity>()?.net != null
                    && ((bool)Get(p, "hasPlayerEnteredRange") || (float)Get(p, "resetTimeElapsed") > 0f || p.lastNormalizedRadiation > 0f))
                .OrderBy(p => p.GetComponent<BaseEntity>().net.ID.Value).ToList();
            foreach (var p in live)
            {
                var head = $"{X(p.lastNormalizedRadiation)} {X((float)Get(p, "resetTimeElapsed"))} {X((float)Get(p, "timeSpentEmptyWithRads"))} {Get(p, "hasPlayerEnteredRange")}";
                var zone = Get(p, "radiationZone") as TwoTierRadiationZoneSphere;
                var tiers = zone == null ? "-" : $"{zone.gameObject.activeSelf} {Tier(zone.InnerRadiation, zone.Inner)} {Tier(zone.OuterRadiation, zone.Outer)}";
                Debug.Log($"[rsf-tap] ev {p.GetComponent<BaseEntity>().net.ID.Value} PuzzleReset {head} {tiers}");
                n++;
            }
            return n;
        }
    }
}
