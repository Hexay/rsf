using System;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// DropOracle's `world@x,z` ground: dumps the real surface under the drop. `surface` = the
    /// collider the down ray hit; a TerrainCollider adds `terrain` (position, size, resolution, its
    /// material) and `patch` (raw heights and holes of the samples around the drop, row-major in z);
    /// any other collider adds an `scol` line in DropOracle.Col's world-space format. `near` (after
    /// the states) lists every solid collider within 4 m of the body's path, to check that the
    /// replay builds the same statics; each
    /// non-terrain one is followed by `ncol <owner>` (SceneDump.Owner) and its full Col fields.
    /// </summary>
    internal static class DropWorld
    {
        private const int PatchHalf = 8;

        public static void Surface(StringBuilder sb, RaycastHit hit)
        {
            var c = hit.collider;
            sb.Append("surface ").Append(c.GetType().Name).Append(' ').Append(c.name.Replace(' ', '_')).Append(' ').Append(c.gameObject.layer);
            DropOracle.V(sb, hit.point); DropOracle.V(sb, hit.normal); sb.Append('\n');
            if (c is TerrainCollider tc) Terrain(sb, tc, hit.point);
            else DropOracle.Col(sb, null, c, "scol");
        }

        /// The `near` / `ncol` lines: every solid collider within 4 m of the body's path.
        public static void Near(StringBuilder sb, Bounds path)
        {
            foreach (var n in Physics.OverlapBox(path.center, path.extents + new Vector3(4f, 4f, 4f), Quaternion.identity, ~0, QueryTriggerInteraction.Ignore))
            {
                sb.Append("near ").Append(n.GetType().Name).Append(' ').Append(n.name.Replace(' ', '_')).Append(' ').Append(n.gameObject.layer);
                DropOracle.V(sb, n.bounds.min); DropOracle.V(sb, n.bounds.max); sb.Append('\n');
                if (!(n is TerrainCollider)) { DropOracle.Col(sb, null, n, "ncol " + SceneDump.Owner(n)); Rb(sb, n); }
            }
        }

        /// `nrb <has attachedRigidbody> <isKinematic>` after an `ncol`: kinematic colliders are
        /// PxRigidDynamic actors, not statics.
        public static void Rb(StringBuilder sb, Collider c)
        {
            var rb = c.attachedRigidbody;
            sb.Append("nrb ").Append(rb != null ? 1 : 0).Append(' ').Append(rb != null && rb.isKinematic ? 1 : 0).Append('\n');
        }

        /// `prefab:` ground: `path,qx,qy,qz,qw,scale` (hex f32, '|' = space) spawned at `at`.
        public static BaseEntity SpawnProp(string spec, Vector3 at)
        {
            var w = spec.Split(',');
            float H(int i) => BitConverter.Int32BitsToSingle((int)uint.Parse(w[i], System.Globalization.NumberStyles.HexNumber));
            var e = GameManager.server.CreateEntity(w[0].Replace('|', ' '), at, new Quaternion(H(1), H(2), H(3), H(4)));
            e.transform.localScale = Vector3.one * H(5);
            e.Spawn();
            return e;
        }

        /// The body's start over a prop: offset (x, z) from it, `offset.y` above the first hit below.
        public static Vector3 Above(BaseEntity prop, Vector3 offset)
        {
            var p = prop.transform.position;
            var from = new Vector3(p.x + offset.x, p.y + 100f, p.z + offset.z);
            if (!Physics.Raycast(from, Vector3.down, out var hit, 200f, ~0, QueryTriggerInteraction.Ignore))
                throw new Exception("nothing under the prop offset " + offset);
            return new Vector3(from.x, hit.point.y + offset.y, from.z);
        }

        /// `auto@x,z[,filter]`: the (x, z) of the bounds centre of the nearest collider (within
        /// 100 m) whose entity prefab contains `filter`. Autospawns differ per boot.
        public static float[] NearestEntity(float x, float z, string filter)
        {
            var at = new Vector3(x, TerrainMeta.HeightMap.GetHeight(new Vector3(x, 0f, z)), z);
            Collider best = null;
            float bestD = float.MaxValue;
            foreach (var c in Physics.OverlapSphere(at, 100f, ~0, QueryTriggerInteraction.Ignore))
            {
                var e = c.GetComponentInParent<BaseEntity>();
                if (e == null || !e.PrefabName.Contains(filter)) continue;
                var d = new Vector2(c.bounds.center.x - x, c.bounds.center.z - z).sqrMagnitude;
                if (d < bestD) { bestD = d; best = c; }
            }
            if (best == null) throw new Exception("no " + filter + " entity near " + x + "," + z);
            return new[] { best.bounds.center.x, best.bounds.center.z };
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
