using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// `terrain` lines: each TerrainCollider's TerrainData (size, heightmap scale/resolution), its
    /// live NpShape and StaticCore words (as PxShapes) and, after `ptr <word>`, 96 words at every
    /// pointer in shape words 36–52 (the PxHeightFieldGeometry's Gu::HeightField among them), for
    /// fitting the heightfield sweep (docs/physics/PHYSICS.md § Native oracle).
    /// </summary>
    internal static class PxTerrain
    {
        /// `samples`: where the first heightfield's raw PxHeightFieldSamples go (HeightField word 20 =
        /// mData.samples, word 26 = mSampleStride, word 27 = mNbSamples).
        internal static string Lines(string samples)
        {
            var sb = new StringBuilder();
            foreach (var tc in Object.FindObjectsByType<TerrainCollider>(FindObjectsSortMode.None))
            {
                var d = tc.terrainData;
                var t = tc.transform;
                sb.Append("terrain ").Append(tc.name);
                Hex(sb, t.position.x, t.position.y, t.position.z, d.size.x, d.size.y, d.size.z,
                    d.heightmapScale.x, d.heightmapScale.y, d.heightmapScale.z);
                sb.Append(" res ").Append(d.heightmapResolution);
                sb.Append(" bounds");
                Hex(sb, tc.bounds.min.x, tc.bounds.min.y, tc.bounds.min.z, tc.bounds.max.x, tc.bounds.max.y, tc.bounds.max.z);
                PxShapes.Append(sb, tc);
                var shape = PxShapes.Last;
                for (int w = 36; shape != 0 && w <= 52; w += 2)
                {
                    var p = PxIds.P(shape + 4 * w);
                    if (p <= 0x10000 || PxIds.U(p) < 0) continue;
                    sb.Append(" ptr ").Append(w);
                    for (int i = 0; i < 96; i++) sb.Append(' ').Append(((uint)PxIds.U(p + 4 * i)).ToString("x8"));
                    if (w != 40 || samples == null) continue;
                    var raw = PxIds.Bytes(PxIds.P(p + 80), (int)(PxIds.U(p + 104) * PxIds.U(p + 108)));
                    if (raw != null) System.IO.File.WriteAllBytes(samples, raw);
                    samples = null;
                }
                sb.Append('\n');
            }
            return sb.ToString();
        }

        private static void Hex(StringBuilder sb, params float[] v)
        {
            foreach (var f in v) sb.Append(' ').Append(((uint)System.BitConverter.SingleToInt32Bits(f)).ToString("x8"));
        }
    }
}
