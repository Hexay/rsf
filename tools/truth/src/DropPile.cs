using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// DropOracle's bodies and its multi-body cases. A case line may be followed by
    /// `+ <step> <body> px py pz qx qy qz qw vx vy vz wx wy wz`: another body spawned after state
    /// `step` (before the next Physics.Simulate), as a pile forms. Each writes `xbody <i>` (the
    /// `body` fields), `xcol <i>` (its colliders) and `xs <i> <k>` (its state after step k, from
    /// its spawn on), i = 1, 2, … in line order. An `entity:` without a Rigidbody is a prop: it
    /// writes only `prop <i> <collider instance id> <layer> <name>` lines, lives until after `near`,
    /// and step -1 spawns it before the case's body.
    /// </summary>
    internal static class DropPile
    {
        internal sealed class Extra
        {
            public int At;
            public string Spec;
            public Vector3 Pos, Vel, Ang;
            public Quaternion Rot;
            public Rigidbody Rb;
            public BaseEntity Entity;
            public GameObject Body;
        }

        /// A float word: decimal, or `#` + f32 bits in hex.
        internal static float F(string w) => w.StartsWith("#")
            ? BitConverter.Int32BitsToSingle((int)uint.Parse(w.Substring(1), System.Globalization.NumberStyles.HexNumber))
            : float.Parse(w, System.Globalization.CultureInfo.InvariantCulture);

        internal static Extra Parse(string[] t) => new Extra
        {
            At = int.Parse(t[1]),
            Spec = t[2],
            Pos = new Vector3(F(t[3]), F(t[4]), F(t[5])),
            Rot = new Quaternion(F(t[6]), F(t[7]), F(t[8]), F(t[9])),
            Vel = new Vector3(F(t[10]), F(t[11]), F(t[12])),
            Ang = new Vector3(F(t[13]), F(t[14]), F(t[15])),
        };

        /// Creates the body `spec` (see DropOracle) at `pos`, `rot` launched at `vel`, `ang`.
        internal static Rigidbody Spawn(string spec, Vector3 pos, Quaternion rot, Vector3 vel, Vector3 ang, out BaseEntity entity, out GameObject body)
        {
            entity = null;
            Rigidbody rb;
            if (spec.StartsWith("item:"))
            {
                var item = ItemManager.CreateByName(spec.Substring(5), 1);
                entity = item.Drop(pos, vel, rot);
                body = entity.gameObject;
                rb = body.GetComponent<Rigidbody>();
            }
            else if (spec.StartsWith("entity:"))
            {
                entity = GameManager.server.CreateEntity(spec.Substring(7).Replace('|', ' '), pos, rot);
                entity.Spawn();
                body = entity.gameObject;
                rb = body.GetComponent<Rigidbody>();
                if (vel != Vector3.zero) rb.linearVelocity = vel;
            }
            else
            {
                var s = spec.Split(':');
                var he = s[1].Split(',').Select(x => float.Parse(x, System.Globalization.CultureInfo.InvariantCulture)).ToArray();
                body = new GameObject("rsf-drop-raw");
                body.transform.SetPositionAndRotation(pos, rot);
                body.AddComponent<BoxCollider>().size = new Vector3(he[0] * 2f, he[1] * 2f, he[2] * 2f);
                rb = body.AddComponent<Rigidbody>();
                rb.collisionDetectionMode = s.Length > 2
                    ? (CollisionDetectionMode)Enum.Parse(typeof(CollisionDetectionMode), s[2])
                    : CollisionDetectionMode.ContinuousSpeculative;
                rb.linearVelocity = vel;
            }
            if (ang != Vector3.zero) rb.angularVelocity = ang;
            return rb;
        }

        /// Spawns the extras due after state `k` and dumps their setup and state `k`.
        internal static void SpawnDue(StringBuilder sb, List<Extra> extras, int k)
        {
            for (int i = 0; i < extras.Count; i++)
            {
                var x = extras[i];
                if (x.At != k) continue;
                PxIds.Line(sb, "pool-pre " + (i + 1));
                x.Rb = Spawn(x.Spec, x.Pos, x.Rot, x.Vel, x.Ang, out x.Entity, out x.Body);
                Physics.SyncTransforms();
                var tag = " " + (i + 1);
                if (x.Rb == null)
                {
                    foreach (var c in x.Body.GetComponentsInChildren<Collider>(true))
                        sb.Append("prop").Append(tag).Append(' ').Append(c.GetInstanceID()).Append(' ').Append(c.gameObject.layer)
                          .Append(' ').Append(c.name.Replace(' ', '_')).Append('\n');
                    continue;
                }
                PxIds.Line(sb, "ids" + tag, x.Rb);
                sb.Append("xbody").Append(tag).Append(' ').Append(x.Spec).Append(' ').Append(x.At);
                DropOracle.BodyFields(sb, x.Rb);
                foreach (var c in x.Body.GetComponentsInChildren<Collider>(true)) DropOracle.Col(sb, x.Rb.transform, c, "xcol" + tag);
                States(sb, extras, k, i);
            }
        }

        /// `xs` lines for every spawned extra (only extra `only` when ≥ 0).
        internal static void States(StringBuilder sb, List<Extra> extras, int k, int only = -1)
        {
            for (int i = 0; i < extras.Count; i++)
            {
                if (extras[i].Rb == null || (only >= 0 && i != only)) continue;
                sb.Append("xs ").Append(i + 1);
                DropOracle.State(sb, k, extras[i].Rb);
            }
        }

        internal static void Encapsulate(ref Bounds b, List<Extra> extras)
        {
            foreach (var x in extras.Where(x => x.Rb != null)) b.Encapsulate(x.Rb.position);
        }

        internal static void Kill(List<Extra> extras, bool props)
        {
            foreach (var x in extras.Where(x => x.Body != null && (x.Rb == null) == props))
            {
                if (x.Entity != null) x.Entity.Kill();
                else UnityEngine.Object.DestroyImmediate(x.Body);
            }
        }
    }
}
