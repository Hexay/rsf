using System.Collections.Generic;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// The CH47's part of `rsf.dumpev` (docs/server/EVENTS.md § CH47): `name=value` tokens of
    /// CH47HelicopterAIController, its input state, rigid body velocities and CH47AIBrain (each state's
    /// timers in `states` order), the dropped hackable crate, and the NPCs it carries by local pose.
    /// rsf-server's `events::ch47::dump` writes the same names in the same order.
    /// </summary>
    internal static class ScenarioCh47
    {
        private static readonly string[] Ctrl =
        {
            "numCrates", "shouldLand", "landingTarget", "aimDirOverride", "_aimDirection", "_moveTarget", "altOverride",
            "currentDesiredAltitude", "altitudeProtection", "hoverHeight", "currentThrottle", "avgThrust", "avgTerrainHeight",
            "hoverForceScale",
        };

        private static readonly string[] Input = { "throttle", "roll", "yaw", "pitch" };

        private static readonly Dictionary<AIState, string[]> StateFields = new Dictionary<AIState, string[]>
        {
            { AIState.DropCrate, new[] { "nextDropTime" } },
            { AIState.Egress, new[] { "killing", "egressAltitueAchieved" } },
            { AIState.Land, new[] { "landedForSeconds", "lastLandtime", "landingHeight", "nextDismountTime" } },
        };

        private static string F(object v) => ScenarioHeli.Fmt(v);

        public static string Extra(CH47HelicopterAIController h)
        {
            var b = h.GetComponent<CH47AIBrain>();
            var rb = h.rigidBody;
            var t = new List<string> { ScenarioHeli.Tokens(h, "", Ctrl), ScenarioHeli.Tokens(AccessTools.Field(typeof(BaseHelicopter), "currentInputState").GetValue(h), "in.", Input) };
            t.Add($"vel={F(rb.linearVelocity)} angvel={F(rb.angularVelocity)}");
            t.Add($"parented={F(AccessTools.Field(typeof(CH47HelicopterAIController), "parentedNpcs").GetValue(h))}");
            if (b == null) return string.Join(" ", t) + " brain=-";
            var states = (Dictionary<AIState, BaseAIBrain.BasicAIState>)AccessTools.Field(typeof(BaseAIBrain), "states").GetValue(b);
            t.Add($"state={(b.CurrentState == null ? 0 : (int)b.CurrentState.StateType)} mip={F(b.mainInterestPoint)} age={F(b.Age)}");
            foreach (var kv in states ?? new Dictionary<AIState, BaseAIBrain.BasicAIState>())
            {
                var s = kv.Value;
                var extra = StateFields.TryGetValue(kv.Key, out var names) ? "," + string.Join(",", names.Select(n => F(AccessTools.Field(s.GetType(), n).GetValue(s)))) : "";
                t.Add($"{kv.Key}={F(s.TimeInState)},{F(AccessTools.Field(typeof(BaseAIBrain.BasicAIState), "_lastStateExitTime").GetValue(s))}{extra}");
            }
            var visited = (b.PathFinder as CH47PathFinder)?.visitedPatrolPoints;
            t.Add($"visited={(visited == null ? "-" : string.Join(";", visited.Select(v => F(v))))}");
            return string.Join(" ", t);
        }

        /// <summary>An NPC riding a CH47: mounted on one of its seats, or a BaseNPC2 parented to it.</summary>
        public static CH47HelicopterAIController CarrierOf(BaseEntity e)
        {
            if (!(e is BaseCombatEntity)) return null;
            var mounted = (e as BasePlayer)?.GetMountedVehicle() as CH47HelicopterAIController;
            return mounted != null ? mounted : (e is Rust.Ai.Gen2.BaseNPC2 ?e.GetParentEntity() as CH47HelicopterAIController : null);
        }

        /// <summary>A rider's line after its type: pose local to the CH47, flags, `ch47`, health, lifestate.</summary>
        public static string Line(BaseEntity e, CH47HelicopterAIController h)
        {
            var t = h.transform;
            var lp = t.InverseTransformPoint(e.transform.position);
            var lr = Quaternion.Inverse(t.rotation) * e.transform.rotation;
            var c = (BaseCombatEntity)e;
            return $"{F(lp).Replace(',', ' ')} {F(lr).Replace(',', ' ')} {(int)e.flags} ch47 {F(c.health)} {(int)c.lifestate}";
        }

        public static string Crate(HackableLockedCrate c)
        {
            var items = c.inventory?.itemList.OrderBy(i => i.position).Select(i => $"{i.info.shortname}:{i.amount}") ?? Enumerable.Empty<string>();
            var tokens = new[] { "wasDropped", "hasLanded", "hackSeconds" }.Select(n => F(AccessTools.Field(typeof(HackableLockedCrate), n).GetValue(c)));
            return $"{c.isLootable} {string.Join(" ", tokens)} {string.Join(",", items)}";
        }
    }
}
