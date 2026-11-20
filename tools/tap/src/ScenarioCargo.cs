using System.Linq;

namespace Rsf.Tap
{
    /// <summary>
    /// The cargo ship's part of `rsf.dumpev` (docs/server/EVENTS.md § Cargo ship): `name=value`
    /// tokens of CargoShip's state (ScenarioHeli.Fmt), and what rides it — LootContainers and NPC
    /// players parented to it — with their local pose. rsf-server's `events::cargo::dump` writes the same.
    /// </summary>
    internal static class ScenarioCargo
    {
        private static readonly string[] Fields =
        {
            "targetNodeIndex", "layoutChoice", "currentHarborApproachNode", "harborIndex", "isDoingHarborApproach",
            "dockCount", "shouldLookAhead", "lifetime", "currentVelocity", "currentThrottle", "currentTurnSpeed",
            "turnScale", "lootRoundsPassed", "hornCount", "currentRadiation", "egressing", "lastSpeed",
            "availableCrateSpawnIndices",
        };

        public static string Extra(CargoShip s) =>
            $"{ScenarioHeli.Tokens(s, "", Fields)} children={s.children.Count}";

        private static readonly string[] CraneFields =
        {
            "currentPickupState", "moveDelay", "lockOnTime", "maxTargetHeight", "startForward",
        };

        /// <summary>A pickup crane's state: its fields, ServerTowerGrab's local position, the queue and the move's target.</summary>
        public static string Crane(HarborCraneContainerPickup c)
        {
            var t = typeof(HarborCraneContainerPickup);
            var moves = (System.Collections.IList)HarmonyLib.AccessTools.Field(t, "movesToMake").GetValue(c);
            var inProcess = HarmonyLib.AccessTools.Field(t, "moveInProcess").GetValue(c) != null;
            var parent = HarmonyLib.AccessTools.Field(t, "toParent").GetValue(c);
            var uid = parent == null ? 0 : ((NetworkableId)HarmonyLib.AccessTools.Field(parent.GetType(), "uid").GetValue(parent)).Value;
            return $"{ScenarioHeli.Tokens(c, "", CraneFields)} towerGrab={ScenarioHeli.Fmt(c.ServerTowerGrab.localPosition)} " +
                   $"moves={moves.Count} inProcess={inProcess} toParent={uid}";
        }

        /// <summary>A CargoShipContainer's parent net id (0 = none).</summary>
        public static string Container(CargoShipContainer c) => $"parent={c.GetParentEntity()?.net?.ID.Value ?? 0}";

        public static bool IsShipChild(BaseEntity e) =>
            (e is LootContainer || e is NPCPlayer) && e.GetParentEntity() is CargoShip;

        /// <summary>A ship child's pose and extra: local pose, flags, `local`, then a crate's items (`shortname:amount` by slot).</summary>
        public static string Line(BaseEntity e)
        {
            var t = e.transform;
            var items = (e as LootContainer)?.inventory?.itemList.OrderBy(i => i.position).Select(i => $"{i.info.shortname}:{i.amount}");
            return $"{ScenarioHeli.Fmt(t.localPosition).Replace(',', ' ')} {ScenarioHeli.Fmt(t.localRotation).Replace(',', ' ')} {(int)e.flags} " +
                   $"local {string.Join(",", items ?? Enumerable.Empty<string>())}";
        }
    }
}
