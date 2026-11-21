using System;
using System.IO;
using System.Text;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// Physics oracle for crates/rsf-physics (docs/physics/PHYSICS.md): reads probes written by
    /// `rsf-physics sample` from RSF_PHYSICS_IN, answers each with Physics.Raycast / SphereCast
    /// (QueryTriggerInteraction.Ignore) and TerrainMeta.HeightMap.GetHeight/GetNormal at the probe's
    /// origin, writes RSF_PHYSICS_OUT (+ ".caps" for capsule hits), then RSF_PHYSICS_OUT + ".done".
    /// </summary>
    internal static class PhysicsOracle
    {
        public static bool Armed => !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("RSF_PHYSICS_IN"));

        public static void Run()
        {
            var input = Environment.GetEnvironmentVariable("RSF_PHYSICS_IN");
            var output = Environment.GetEnvironmentVariable("RSF_PHYSICS_OUT");
            var bytes = File.ReadAllBytes(input);
            int count = bytes.Length / 36;
            var caps = new StringBuilder();
            using (var w = new BinaryWriter(File.Create(output)))
            {
                for (int i = 0; i < count; i++)
                {
                    int at = i * 36;
                    float F(int k) => BitConverter.ToSingle(bytes, at + k * 4);
                    var origin = new Vector3(F(0), F(1), F(2));
                    var dir = new Vector3(F(3), F(4), F(5));
                    float max = F(6), radius = F(7);
                    int mask = BitConverter.ToInt32(bytes, at + 32);
                    var ray = new Ray(origin, dir);
                    RaycastHit hit;
                    bool any = radius > 0f
                        ? Physics.SphereCast(ray, radius, out hit, max, mask, QueryTriggerInteraction.Ignore)
                        : Physics.Raycast(ray, out hit, max, mask, QueryTriggerInteraction.Ignore);
                    w.Write((byte)(any ? 1 : 0));
                    w.Write(any ? hit.distance : 0f);
                    V(w, any ? hit.point : Vector3.zero);
                    V(w, any ? hit.normal : Vector3.zero);
                    w.Write(any ? hit.collider.gameObject.layer : -1);
                    w.Write(TerrainMeta.HeightMap.GetHeight(origin));
                    V(w, TerrainMeta.HeightMap.GetNormal(origin));
                    var name = Encoding.UTF8.GetBytes(any ? hit.collider.transform.root.name + "/" + hit.collider.name : "");
                    w.Write((ushort)name.Length);
                    w.Write(name);
                    if (any && hit.collider is CapsuleCollider c)
                    {
                        var t = c.transform;
                        caps.Append(i);
                        foreach (var f in new[]
                        {
                            t.position.x, t.position.y, t.position.z, t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w,
                            t.lossyScale.x, t.lossyScale.y, t.lossyScale.z, c.center.x, c.center.y, c.center.z,
                            c.radius, c.height, c.direction, c.bounds.center.x, c.bounds.center.y, c.bounds.center.z,
                            c.bounds.extents.x, c.bounds.extents.y, c.bounds.extents.z,
                        })
                            caps.Append(' ').Append(((uint)BitConverter.SingleToInt32Bits(f)).ToString("x8"));
                        PxShapes.Append(caps, c);
                        caps.Append('\n');
                    }
                }
            }
            // One line per CapsuleCollider hit: its transform, lossyScale, collider fields and bounds.
            File.WriteAllText(output + ".caps", caps.ToString());
            File.WriteAllText(output + ".terrain", PxTerrain.Lines(output + ".samples"));
            File.WriteAllText(output + ".backfaces", PhysicsOracleBackfaces.Lines(bytes, count));
            File.WriteAllText(output + ".done", count.ToString());
            Debug.Log($"[rsf-truth] physics oracle answered {count} probes");
        }

        private static void V(BinaryWriter w, Vector3 v)
        {
            w.Write(v.x);
            w.Write(v.y);
            w.Write(v.z);
        }
    }
}
