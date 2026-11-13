using System.IO;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// shore.&lt;size&gt;.&lt;seed&gt;.bin: TerrainTexturing's mainland and deep-sea <c>ShoreData</c>
    /// (GetCoarseVectorToShore / GetCoarseDistanceToShore) and DeepSeaManager.DeepSeaBounds, LE.
    /// Layout: "RSFSHOR1", i32 worldSize, u32 seed, f32×3 bounds centre, f32×3 extents; then per map
    /// (mainland, deep sea): i32 mapSize, f32 distanceScale, f32×3 position, size, oneOverSize,
    /// f32 defaultDistance, f32×4 defaultVector, f32[n²] distances, f32×4[n²] vectors.
    /// The deep-sea map holds its defaults until ApplyBakedDeepSeaVectors (deep sea open).
    /// </summary>
    internal static class ShoreDump
    {
        public static void Shore(Out o)
        {
            var tt = TerrainTexturing.Instance;
            var mainland = (TerrainTexturing.ShoreData)HarmonyLib.AccessTools.Field(typeof(TerrainTexturing), "MainlandShoreData").GetValue(tt);
            var deep = (TerrainTexturing.ShoreData)HarmonyLib.AccessTools.Field(typeof(TerrainTexturing), "DeepSeaShoreData").GetValue(tt);
            var ms = new MemoryStream();
            var w = new BinaryWriter(ms);
            w.Write(System.Text.Encoding.ASCII.GetBytes("RSFSHOR1"));
            w.Write((int)World.Size);
            w.Write((uint)World.Seed);
            var b = DeepSeaManager.DeepSeaBounds;
            V3(w, b.center);
            V3(w, b.extents);
            Map(w, mainland);
            Map(w, deep);
            w.Flush();
            o.WriteBytes($"shore.{World.Size}.{World.Seed}.bin", ms.ToArray(), mainland.ShoreMapSize * mainland.ShoreMapSize);
        }

        private static void Map(BinaryWriter w, TerrainTexturing.ShoreData d)
        {
            w.Write(d.ShoreMapSize);
            w.Write(d.ShoreDistanceScale);
            V3(w, d.Position);
            V3(w, d.Size);
            V3(w, d.OneOverSize);
            w.Write(d.DefaultDistance);
            V4(w, d.DefaultVector);
            var n = d.ShoreMapSize * d.ShoreMapSize;
            for (var i = 0; i < n; i++) w.Write(d.ShoreDistances[i]);
            for (var i = 0; i < n; i++) V4(w, d.ShoreVectors[i]);
        }

        private static void V3(BinaryWriter w, Vector3 v) { w.Write(v.x); w.Write(v.y); w.Write(v.z); }

        private static void V4(BinaryWriter w, Vector4 v) { w.Write(v.x); w.Write(v.y); w.Write(v.z); w.Write(v.w); }
    }
}
