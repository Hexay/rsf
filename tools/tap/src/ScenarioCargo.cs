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
