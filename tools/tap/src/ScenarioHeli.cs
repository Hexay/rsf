using System;
using System.Collections;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// The patrol helicopter's part of `rsf.dumpev` (docs/server/HELI.md): `name=value` tokens for
    /// PatrolHelicopterAI's state, the body's health and weakspots, both door guns and the target
    /// list. Floats/vectors as bits, lists as counts, entities as net ids (0 = none). rsf-server's
    /// `events::heli::dump` writes the same names in the same order.
    /// </summary>
    internal static class ScenarioHeli
    {
        private static readonly string[] Ai =
        {
            "_currentState", "destination", "interestZoneOrigin", "throttleSpeed", "targetThrottleSpeed", "moveSpeed",
            "rotationSpeed", "maxRotationSpeed", "targetRotation", "_lastMoveDir", "pushVec", "targetWindVec",
            "destination_min_dist", "hasInterestZone", "isRetiring", "isDead", "hasAimTarget", "_aimTarget", "aimDoorSide",
            "movementLockingAiming", "currentOrbitDistance", "currentOrbitTime", "orbitPointsReached", "hasEnteredOrbit",
            "breakingOrbit", "orbitStartTime", "maxOrbitDuration", "arrivalTime", "_visitedMonuments", "restrictedPatrolSize",
            "numRocketsLeft", "lastRocketTime", "useNapalm", "puttingDistance", "strafe_target_position",
            "get_out_of_strafe_distance", "lastStrafeTime", "lastNapalmTime", "lastDamageTime", "spawnTime", "_targetList",
            "dangerZones", "noGoZones", "reachedSpinoutLocation", "deathTimeout", "didImpact", "forceTerrainPushback",
            "leftTubeFiredLast",
        };

        private static readonly string[] Gun = { "_target", "lastBurstTime", "lastFireTime", "lastSeenTargetTime", "targetVisible" };

        private static uint Bits(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0);

        internal static string Fmt(object v)
        {
            switch (v)
            {
                case null: return "0";
                case float f: return $"0x{Bits(f):x8}";
                case bool b: return b ? "True" : "False";
                case Enum e: return Convert.ToInt32(e).ToString();
                case int i: return i.ToString();
                case Vector3 p: return $"0x{Bits(p.x):x8},0x{Bits(p.y):x8},0x{Bits(p.z):x8}";
                case Quaternion q: return $"0x{Bits(q.x):x8},0x{Bits(q.y):x8},0x{Bits(q.z):x8},0x{Bits(q.w):x8}";
                case BaseNetworkable n: return n.net == null ? "0" : n.net.ID.Value.ToString();
                case ICollection c: return c.Count.ToString();
                default: return v.ToString();
            }
        }

        internal static string Tokens(object o, string prefix, string[] names) =>
            string.Join(" ", names.Select(n => $"{prefix}{n}={Fmt(AccessTools.Field(o.GetType(), n)?.GetValue(o))}"));

        public static string Extra(PatrolHelicopter h)
        {
            var ai = h.GetComponent<PatrolHelicopterAI>();
            var weak = string.Join(",", h.weakspots.Select(w => Fmt(w.health)));
            var targets = string.Join(",", ai._targetList.Select(t =>
                $"{Fmt(t.ply)}:{Fmt(t.lastSeenTime)}:{Fmt(t.visibleFor)}:{Fmt(t.nextLOSCheck)}"));
            return $"{Tokens(ai, "", Ai)} health={Fmt(h.health)} weakspots={weak} targets={(targets.Length == 0 ? "-" : targets)} " +
                   $"{Tokens(ai.leftGun, "L.", Gun)} {Tokens(ai.rightGun, "R.", Gun)}{HeliRotTap.Tokens(ai)}";
        }
    }
}
