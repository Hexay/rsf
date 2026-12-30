using System.Collections.Generic;
using System.Linq;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// At each mark whose turn `RelationshipManager.UpdateReputations` (0.05 s, one active player a call) is at, as a RealReadTap
    /// record ("user" 0, state "RelationshipManager.UpdateReputations"): `rts` = [lastReputationUpdateIndex, the net ids in
    /// activePlayerList in its order]. No consumer yet (rsf_server::notify::relationship_port).
    /// </summary>
    internal static class ReputationTap
    {
        private static readonly AccessTools.FieldRef<RelationshipManager, int> Index =
            AccessTools.FieldRefAccess<RelationshipManager, int>("lastReputationUpdateIndex");

        public static void Mark()
        {
            var manager = RelationshipManager.ServerInstance;
            if (!RandTap.OnMain || manager == null) return;
            var rts = new List<uint> { (uint)Index(manager) };
            rts.AddRange(BasePlayer.activePlayerList.Select(p => (uint)(p.net?.ID.Value ?? 0)));
            RealReadTap.Record("RelationshipManager.UpdateReputations", 0, rts);
        }
    }
}
