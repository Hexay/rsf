using System.Collections.Generic;
using System.Linq;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// ServerBuildingManager.Cycle's place at a mark (static state no save holds), as RealReadTap records of user 0:
    /// "ServerBuildingManager.WorldDecayTick" `rts` = [decayTickWorldIndex, the net ids of the entities in no building, in list order];
    /// "ServerBuildingManager.BuildingDecayTick" `rts` = [decayTickBuildingIndex, decayTickEntityIndex, then per building its
    /// entity count and their net ids]. Consumed by rsf_server::clocks::reads.
    /// </summary>
    internal static class DecayOrderTap
    {
        private static readonly AccessTools.FieldRef<ServerBuildingManager, int> BuildingIndex = Index("decayTickBuildingIndex");
        private static readonly AccessTools.FieldRef<ServerBuildingManager, int> EntityIndex = Index("decayTickEntityIndex");
        private static readonly AccessTools.FieldRef<ServerBuildingManager, int> WorldIndex = Index("decayTickWorldIndex");
        private static readonly AccessTools.FieldRef<BuildingManager, ListHashSet<DecayEntity>> Loose =
            AccessTools.FieldRefAccess<BuildingManager, ListHashSet<DecayEntity>>("decayEntities");

        private static AccessTools.FieldRef<ServerBuildingManager, int> Index(string name) => AccessTools.FieldRefAccess<ServerBuildingManager, int>(name);

        public static void Mark()
        {
            var m = BuildingManager.server;
            if (!RandTap.OnMain || m == null) return;
            var world = new List<uint> { (uint)WorldIndex(m) };
            world.AddRange(Ids(Loose(m)));
            RealReadTap.Record("ServerBuildingManager.WorldDecayTick", 0, world);
            var built = new List<uint> { (uint)BuildingIndex(m), (uint)EntityIndex(m) };
            foreach (var b in m.buildingDictionary.Values)
            {
                built.Add((uint)b.decayEntities.Count);
                built.AddRange(Ids(b.decayEntities));
            }
            RealReadTap.Record("ServerBuildingManager.BuildingDecayTick", 0, built);
        }

        private static IEnumerable<uint> Ids(ListHashSet<DecayEntity> entities) =>
            entities.Values.Select(e => e == null || e.net == null ? 0u : (uint)e.net.ID.Value);
    }
}
