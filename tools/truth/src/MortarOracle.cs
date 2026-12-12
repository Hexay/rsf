using System;
using System.IO;
using System.Reflection;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// Mortar mount-anchor oracle (docs/physics/PHYSICS.md § Sphere sweeps): reads RSF_MORTAR_IN, one
    /// line per pose of 15 hex f32 bits (root position, root rotation, yaw and pitch local
    /// rotations). Spawns one mortar, applies each pose, syncs physics and writes to RSF_MORTAR_OUT
    /// the stored pose, BallistaGun.MoveMountAnchor's SphereCast hit, the anchor's localPosition
    /// after the real MoveMountAnchor, and every enabled capsule's Unity pose, PhysX bounds,
    /// lossyScale, radius and height.
    /// </summary>
    internal static class MortarOracle
    {
        private const string Prefab = "assets/prefabs/deployable/mortar/mortar.entity.prefab";
        private const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_MORTAR_IN"));

        public static void Run()
        {
            var output = Environment.GetEnvironmentVariable("RSF_MORTAR_OUT");
            var lines = File.ReadAllLines(Environment.GetEnvironmentVariable("RSF_MORTAR_IN"));
            var gun = (BallistaGun)GameManager.server.CreateEntity(Prefab, new Vector3(0f, 500f, 0f), Quaternion.identity);
            var created = new StringBuilder();
            if (AllTree)
            {
                created.Append("created");
                AllSlots(created, gun.GetComponentsInChildren<Collider>(true));
                created.Append('\n');
            }
            gun.Spawn();
            var pitch = (Transform)typeof(BallistaGun).GetField("pitchTransform", Any).GetValue(gun);
            var original = (Vector3)typeof(BallistaGun).GetField("originalLocalMountPos", Any).GetValue(gun);
            var move = typeof(BallistaGun).GetMethod("MoveMountAnchor", Any);
            var capsules = gun.GetComponentsInChildren<CapsuleCollider>(true);
            var sb = created;
            if (AllTree)
            {
                Physics.SyncTransforms();
                sb.Append("spawned");
                AllSlots(sb, gun.GetComponentsInChildren<Collider>(true));
                sb.Append('\n');
            }
            foreach (var line in lines)
            {
                var f = Array.ConvertAll(line.Split(' '), h => BitConverter.ToSingle(BitConverter.GetBytes(Convert.ToUInt32(h, 16)), 0));
                var t = gun.transform;
                t.position = new Vector3(f[0], f[1], f[2]);
                t.rotation = new Quaternion(f[3], f[4], f[5], f[6]);
                if (PitchFirst)
                {
                    pitch.localRotation = new Quaternion(f[11], f[12], f[13], f[14]);
                    gun.yawTransform.localRotation = new Quaternion(f[7], f[8], f[9], f[10]);
                }
                else
                {
                    gun.yawTransform.localRotation = new Quaternion(f[7], f[8], f[9], f[10]);
                    pitch.localRotation = new Quaternion(f[11], f[12], f[13], f[14]);
                }
                gun.mountAnchor.localPosition = original;
                Physics.SyncTransforms();
                V(sb, "root", t.position); Q(sb, t.rotation); Q(sb, gun.yawTransform.localRotation); Q(sb, pitch.localRotation);
                var origin = gun.mountAnchor.parent.TransformPoint(original) + Vector3.up * 0.8f;
                V(sb, " origin", origin);
                if (Physics.SphereCast(origin, 0.05f, Vector3.down, out var hit, 2f, 1503731969))
                {
                    V(sb, " hit", hit.point); V(sb, "", hit.normal); F(sb, hit.distance);
                    sb.Append(' ').Append(hit.collider.gameObject.layer).Append(' ').Append(hit.collider.name.Replace(' ', '_'));
                }
                else sb.Append(" nohit");
                move.Invoke(gun, null);
                V(sb, " anchor", gun.mountAnchor.localPosition);
                gun.mountAnchor.localPosition = original;
                foreach (var c in capsules)
                {
                    if (!c.enabled || !c.gameObject.activeInHierarchy) continue;
                    sb.Append(" cap ").Append(c.gameObject.layer).Append(' ').Append(c.attachedRigidbody != null ? 1 : 0);
                    V(sb, "", c.transform.position); Q(sb, c.transform.rotation);
                    V(sb, "", c.bounds.center); V(sb, "", c.bounds.extents);
                    V(sb, " ls", c.transform.lossyScale); F(sb, c.radius); F(sb, c.height);
                }
                if (Tree) TreeSlots(sb, capsules);
                if (AllTree) AllSlots(sb, gun.GetComponentsInChildren<Collider>(true));
                sb.Append('\n');
            }
            File.WriteAllText(output, sb.ToString());
            File.WriteAllText(output + ".done", lines.Length.ToString());
            Debug.Log($"[rsf-truth] mortar oracle answered {lines.Length} poses");
        }

        /// RSF_MORTAR_ORDER=py: the pitch node is set before the yaw node (default yaw first).
        private static bool PitchFirst => Environment.GetEnvironmentVariable("RSF_MORTAR_ORDER") == "py";

        /// RSF_MORTAR_TREE=1: each pose also writes the capsules' static-pruner slots (research/physics/query-order.md).
        private static bool Tree => Environment.GetEnvironmentVariable("RSF_MORTAR_TREE") == "1";

        /// RSF_MORTAR_TREE=all: a `spawned` line right after Spawn, and on every pose, each of the gun's
        /// colliders in GetComponentsInChildren order with its pruner leaf (or `-`) and that leaf's subtree path.
        private static bool AllTree => Environment.GetEnvironmentVariable("RSF_MORTAR_TREE") == "all";

        /// ` all` then per collider: `[type layer trigger enabled active leaf parent slot path box-min×3 box-max×3]`,
        /// path = child slots from the root (1|2), the order a dot tie walks.
        private static void AllSlots(StringBuilder sb, Collider[] colliders)
        {
            var log = new StringBuilder();
            if (!PxPruner.Snapshot(log, out var nodes, out var leaves)) { sb.Append(" all -"); return; }
            var leafOf = new System.Collections.Generic.Dictionary<Collider, int>();
            foreach (var kv in leaves) if (kv.Value != null) leafOf[kv.Value] = kv.Key;
            sb.Append(" all");
            foreach (var c in colliders)
            {
                sb.Append(" [").Append(c.GetType().Name).Append(' ').Append(c.gameObject.layer).Append(' ')
                    .Append(c.isTrigger ? 1 : 0).Append(c.enabled ? 1 : 0).Append(c.gameObject.activeInHierarchy ? 1 : 0);
                if (!leafOf.TryGetValue(c, out var i)) { sb.Append(" -]"); continue; }
                var n = nodes[i];
                var p = nodes.TryGetValue(n.Parent, out var pn) ? pn : default;
                sb.Append(' ').Append(i).Append(' ').Append(n.Parent).Append(' ').Append(p.C1 == i ? 1 : 2).Append(' ');
                var path = new StringBuilder();
                for (int k = i; nodes.TryGetValue(k, out var kn) && nodes.TryGetValue(kn.Parent, out var up); k = kn.Parent)
                    path.Insert(0, up.C1 == k ? '1' : '2');
                sb.Append(path.Length > 0 ? path.ToString() : "r");
                for (int k = 0; k < 6; k++) sb.Append(' ').Append(n.Box[k].ToString("x8"));
                sb.Append(']');
            }
        }

        /// ` tree` then per capsule: layer, leaf node, parent, its child slot (1|2), the sibling (a
        /// capsule's layer, `n<i>` an inner node), and the leaf box centre as f32 bits.
        private static void TreeSlots(StringBuilder sb, CapsuleCollider[] capsules)
        {
            var log = new StringBuilder();
            if (!PxPruner.Snapshot(log, out var nodes, out var leaves)) { sb.Append(" tree -"); return; }
            var leafOf = new System.Collections.Generic.Dictionary<Collider, int>();
            foreach (var kv in leaves) if (kv.Value != null) leafOf[kv.Value] = kv.Key;
            sb.Append(" tree");
            foreach (var c in capsules)
            {
                if (!c.enabled || !c.gameObject.activeInHierarchy || c.attachedRigidbody != null) continue;
                if (!leafOf.TryGetValue(c, out var i)) { sb.Append(" [").Append(c.gameObject.layer).Append(" ?]"); continue; }
                var n = nodes[i];
                var p = nodes.TryGetValue(n.Parent, out var pn) ? pn : default;
                var slot = p.C1 == i ? 1 : 2;
                var sib = slot == 1 ? p.C2 : p.C1;
                var sibName = leaves.TryGetValue(sib, out var sc) && sc != null ? "L" + sc.gameObject.layer : "n" + sib;
                sb.Append(" [").Append(c.gameObject.layer).Append(' ').Append(i).Append(' ').Append(n.Parent).Append(' ').Append(slot).Append(' ').Append(sibName);
                for (int k = 0; k < 3; k++)
                    F(sb, (BitConverter.ToSingle(BitConverter.GetBytes(n.Box[k]), 0) + BitConverter.ToSingle(BitConverter.GetBytes(n.Box[k + 3]), 0)) * 0.5f);
                sb.Append(']');
            }
        }

        private static void F(StringBuilder sb, float v) => sb.Append(' ').Append(((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8"));

        private static void V(StringBuilder sb, string tag, Vector3 v)
        {
            sb.Append(tag);
            F(sb, v.x); F(sb, v.y); F(sb, v.z);
        }

        private static void Q(StringBuilder sb, Quaternion q)
        {
            F(sb, q.x); F(sb, q.y); F(sb, q.z); F(sb, q.w);
        }
    }
}
