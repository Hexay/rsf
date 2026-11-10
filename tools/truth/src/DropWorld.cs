using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// DropOracle's `world@x,z` ground: dumps the real surface under the drop. `surface` = the
    /// collider the down ray hit; a TerrainCollider adds `terrain` (position, size, resolution, its
    /// material) and `patch` (raw heights and holes of the samples around the drop, row-major in z);
    /// any other collider adds an `scol` line in DropOracle.Col's world-space format. `near` lists
    /// every solid collider within 4 m, to check that the replay builds the same statics.
    /// </summary>
    internal static class DropWorld
    {
        private const int PatchHalf = 8;

        public static void Surface(StringBuilder sb, RaycastHit hit, Vector3 bodyPos)
        {
            var c = hit.collider;
            sb.Append("surface ").Append(c.GetType().Name).Append(' ').Append(c.name.Replace(' ', '_')).Append(' ').Append(c.gameObject.layer);
            DropOracle.V(sb, hit.point); DropOracle.V(sb, hit.normal); sb.Append('\n');
            if (c is TerrainCollider tc) Terrain(sb, tc, hit.point);
            else DropOracle.Col(sb, null, c, "scol");
            foreach (var n in Physics.OverlapBox(bodyPos, new Vector3(4f, 4f, 4f), Quaternion.identity, ~0, QueryTriggerInteraction.Ignore))
            {
                sb.Append("near ").Append(n.GetType().Name).Append(' ').Append(n.name.Replace(' ', '_')).Append(' ').Append(n.gameObject.layer);
                DropOracle.V(sb, n.bounds.min); DropOracle.V(sb, n.bounds.max); sb.Append('\n');
            }
        }

        private static void Terrain(StringBuilder sb, TerrainCollider tc, Vector3 at)
        {
            var td = tc.terrainData;
            var tpos = tc.transform.position;
            int res = td.heightmapResolution;
            sb.Append("terrain"); DropOracle.V(sb, tpos); DropOracle.V(sb, td.size); sb.Append(' ').Append(res);
            DropOracle.F4(sb, tc.contactOffset);
            var m = tc.sharedMaterial;
            if (m == null) sb.Append(" def");
            else
            {
                sb.Append(" mat"); DropOracle.F4(sb, m.staticFriction); DropOracle.F4(sb, m.dynamicFriction); DropOracle.F4(sb, m.bounciness);
                sb.Append(' ').Append((int)m.frictionCombine).Append(' ').Append((int)m.bounceCombine);
            }
            sb.Append('\n');
            int ix = Mathf.RoundToInt((at.x - tpos.x) / td.size.x * (res - 1));
            int iz = Mathf.RoundToInt((at.z - tpos.z) / td.size.z * (res - 1));
            int x0 = Mathf.Clamp(ix - PatchHalf, 0, res - 1), z0 = Mathf.Clamp(iz - PatchHalf, 0, res - 1);
            int w = Mathf.Min(2 * PatchHalf + 1, res - x0), h = Mathf.Min(2 * PatchHalf + 1, res - z0);
            var heights = td.GetHeights(x0, z0, w, h);
            var holes = td.GetHoles(x0, z0, w - 1, h - 1);
            sb.Append("patch ").Append(x0).Append(' ').Append(z0).Append(' ').Append(w).Append(' ').Append(h);
            for (int z = 0; z < h; z++)
                for (int x = 0; x < w; x++) DropOracle.F4(sb, heights[z, x]);
            for (int z = 0; z < h - 1; z++)
                for (int x = 0; x < w - 1; x++) sb.Append(holes[z, x] ? " 1" : " 0");
            sb.Append('\n');
        }
    }
}
