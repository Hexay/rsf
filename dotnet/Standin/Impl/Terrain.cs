using System;
using UnityEngine;

namespace Rsf.Standin
{
    public static partial class RsfWorld
    {
        /// A `TerrainMeta` map at world x/z (kind = rsf_plugins::Terrain), null without a map.
        public static Func<byte, float, float, double?> Terrain = (_, _, _) => null;
    }
}

public partial class TerrainHeightMap
{
    public float GetHeight(Vector3 worldPos) => (float)(Rsf.Standin.RsfWorld.Terrain(0, worldPos.x, worldPos.z) ?? 0);
}

public partial class TerrainWaterMap
{
    public float GetHeight(Vector3 worldPos) => (float)(Rsf.Standin.RsfWorld.Terrain(1, worldPos.x, worldPos.z) ?? 0);
}

public partial class TerrainTopologyMap
{
    public int GetTopology(Vector3 worldPos) => (int)(Rsf.Standin.RsfWorld.Terrain(2, worldPos.x, worldPos.z) ?? 0);

    public bool GetTopology(Vector3 worldPos, int mask) => (GetTopology(worldPos) & mask) != 0;
}

public partial class TerrainBiomeMap
{
    // Kind 0x40 | mask (rsf_plugins::Terrain::Biome); DeepSeaManager.IsInsideDeepSea is not modelled.
    public float GetBiome(Vector3 worldPos, int mask) => (float)(Rsf.Standin.RsfWorld.Terrain((byte)(0x40 | (mask & 0x3F)), worldPos.x, worldPos.z) ?? 0);
}

public static partial class WaterLevel
{
    public static float GetWaterLevel(Vector3 pos, bool waves) => (float)(Rsf.Standin.RsfWorld.Terrain(3, pos.x, pos.z) ?? 0);
}
