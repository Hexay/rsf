using System;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// deepseaheights.json: per deep sea floating city and island ref, its `BakedShoreVectors`
    /// height data as `ApplyBakedDeepSeaVectors` blits it into `TerrainHeightMap.deepSeaHeights` —
    /// `worldSize`, `dimension` (`HeightDimension`), `heightInfo` [x, y], `onlyBakeShoreVectors`,
    /// `heights` (base64 of the shorts, little-endian). Plus `SeaFloorDepth` and the heightmap `res`.
    /// </summary>
    internal static class DeepSeaHeightsDump
    {
        public static void DeepSeaHeights(Out o)
        {
            var root = Out.Obj();
            var m = Game.Prefab("assets/bundled/prefabs/system/deep_sea_manager.prefab")?.GetComponent<DeepSeaManager>();
            root["SeaFloorDepth"] = DeepSeaManager.SeaFloorDepth;
            root["res"] = TerrainMeta.HeightMap != null ? HarmonyLib.Traverse.Create(TerrainMeta.HeightMap).Field("res").GetValue<int>() : 0;
            var prefabs = Out.Obj();
            var refs = (m?.floatingCityRefs ?? new GameObjectRef[0]).Concat(m?.islandRefs ?? new GameObjectRef[0]);
            foreach (var r in refs)
            {
                if (r == null || !r.isValid || prefabs.ContainsKey(r.resourcePath)) continue;
                var b = PrefabAttribute.server.Find<BakedShoreVectors>(StringPool.Get(r.resourcePath));
                var d = b?.ShoreVectorData;
                if (d == null) { prefabs[r.resourcePath] = null; continue; }
                var h = d.HeightData ?? new short[0];
                var bytes = new byte[h.Length * 2];
                Buffer.BlockCopy(h, 0, bytes, 0, bytes.Length);
                var rec = Out.Obj();
                rec["worldSize"] = d.WorldSize;
                rec["dimension"] = d.HeightDimension;
                rec["heightInfo"] = new object[] { d.HeightInfo.x, d.HeightInfo.y };
                rec["onlyBakeShoreVectors"] = b.OnlyBakeShoreVectors;
                rec["hasDistances"] = d.Distances != null;
                rec["heights"] = Convert.ToBase64String(bytes);
                prefabs[r.resourcePath] = rec;
            }
            root["prefabs"] = prefabs;
            o.Write("deepseaheights.json", root, prefabs.Count);
        }
    }
}
