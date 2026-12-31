using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// vines.json: per VineSwingingTree prefab its <c>LaunchPoints</c> in array order (VineLaunchPoint.Index):
    /// the serialized fields (floats as bits), the point's pose and its <c>VineArrivalPoints</c>, both under the
    /// prefab root as in fieldposes.json. The tree's and the stump's own fields are in entities.json.
    /// </summary>
    internal static class VineDump
    {
        public static void Vines(Out o)
        {
            var prefabs = new List<object>();
            foreach (var e in Game.Entities())
            {
                var tree = Game.Prefab(e.Key)?.GetComponent<VineSwingingTree>();
                if (tree == null) continue;
                var root = tree.transform;
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["launchPoints"] = tree.LaunchPoints.Select(p =>
                {
                    if (p == null) return null;
                    var d = Out.Obj();
                    d["pose"] = BaseFieldDump.Pose(p, root);
                    d["parentTreeIsRoot"] = p.ParentTree == tree;
                    d["vineMountablePrefab"] = p.VineMountablePrefab.resourcePath;
                    d["maximumDestinationRange"] = WorldBoundsDump.Bits(p.MaximumDestinationRange);
                    d["minimumDestinationRange"] = WorldBoundsDump.Bits(p.MinimumDestinationRange);
                    d["maxDistanceHeight"] = WorldBoundsDump.Bits(p.maxDistanceHeight);
                    d["minDistanceHeight"] = WorldBoundsDump.Bits(p.minDistanceHeight);
                    d["angle"] = WorldBoundsDump.Bits(p.angle);
                    d["vineSpawnOffset"] = WorldBoundsDump.Bits(p.VineSpawnOffset);
                    d["useLevelDirection"] = p.useLevelDirection;
                    d["arrivalPoints"] = p.VineArrivalPoints.Select(t => BaseFieldDump.Pose(t, root)).ToList();
                    return (object)d;
                }).ToList();
                prefabs.Add(rec);
            }
            var file = Out.Obj();
            file["prefabs"] = prefabs;
            o.Write("vines.json", file, prefabs.Count);
        }
    }
}
