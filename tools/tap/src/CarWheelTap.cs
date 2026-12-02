using System.Globalization;
using System.IO;
using System.Text;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// CarShapesTap's WheelCollider lines (RSF_TAP_CAR_PX_VEL=1), after a car's history line: at init `  wp <i> <path>`
    /// with the setup a PxVehicle wheel is built from, each step `  w <i> en g sm <sprungMass> rpm hit <point> <normal>
    /// <force> <forwardSlip> <sidewaysSlip> col <name> wpos <GetWorldPose position> <rotation>` (the last simulate's
    /// results; research/vehicles/car-sim.md § d3).
    /// </summary>
    internal static class CarWheelTap
    {
        internal static bool On => System.Environment.GetEnvironmentVariable("RSF_TAP_CAR_PX_VEL") == "1";

        internal static void Write(TextWriter o, Component car, bool setup)
        {
            var wheels = car.GetComponentsInChildren<WheelCollider>(true);
            for (int i = 0; i < wheels.Length; i++)
            {
                var w = wheels[i];
                var sb = new StringBuilder(512);
                if (setup)
                {
                    var s = w.suspensionSpring;
                    sb.Append("  wp ").Append(i).Append(' ').Append(Path(w.transform, car.transform)).Append(" radius").F(w.radius)
                        .Append(" mass").F(w.mass).Append(" dist").F(w.suspensionDistance).Append(" spring").F(s.spring).F(s.damper)
                        .F(s.targetPosition).Append(" center").V(w.center).Append(" fapp").F(w.forceAppPointDistance)
                        .Append(" wdamp").F(w.wheelDampingRate).Append(" sst").F(w.sprungMass).Append(" local")
                        .V(w.transform.localPosition).Q(w.transform.localRotation).Append(" lossy").V(w.transform.lossyScale);
                    foreach (var f in new[] { w.forwardFriction, w.sidewaysFriction })
                        sb.Append(" fric").F(f.extremumSlip).F(f.extremumValue).F(f.asymptoteSlip).F(f.asymptoteValue).F(f.stiffness);
                }
                else
                {
                    sb.Append("  w ").Append(i).Append(" en ").Append(w.enabled ? 1 : 0).Append(" g ").Append(w.isGrounded ? 1 : 0)
                        .Append(" sm").F(w.sprungMass).Append(" rpm").F(w.rpm).Append(" torque").F(w.motorTorque).F(w.brakeTorque).F(w.steerAngle);
                    if (w.GetGroundHit(out var hit))
                        sb.Append(" hit").V(hit.point).V(hit.normal).F(hit.force).F(hit.forwardSlip).F(hit.sidewaysSlip)
                            .Append(" col ").Append(hit.collider != null ? hit.collider.name : "-");
                    w.GetWorldPose(out var pos, out var rot);
                    sb.Append(" wpos").V(pos).Q(rot);
                }
                o.WriteLine(sb.ToString());
            }
        }

        private static readonly System.Collections.Generic.Dictionary<int, int> Dumped = new System.Collections.Generic.Dictionary<int, int>();

        /// The first two fixed steps of each car: raw memory around wheel 0's native WheelCollider, to find Unity's live
        /// PxVehicleWheelsSimData. `  vmem <label> <addr> <words…>`: `wc` the native object, `x` its +0x60, `a`/`b` x's +0x50/+0x58,
        /// then `p<i>` every pointer in a/b near them (heap neighbours), 0x600 bytes each.
        internal static void Memory(TextWriter o, Component car)
        {
            var key = car.GetInstanceID();
            Dumped.TryGetValue(key, out var n);
            if (n >= 2) return;
            Dumped[key] = n + 1;
            var wheels = car.GetComponentsInChildren<WheelCollider>(true);
            if (wheels.Length == 0) return;
            var rb = car.GetComponent<Rigidbody>();
            if (n == 1 && rb != null) Scan(o, Rsf.Truth.PxIds.Actor(rb));
            var wc = Rsf.Truth.PxIds.Native(wheels[0]);
            Mem(o, "wc", wc, 0x100);
            var x = Rsf.Truth.PxIds.P(wc + 0x60);
            Mem(o, "x", x, 0x100);
            var seen = new System.Collections.Generic.HashSet<long>();
            int k = 0;
            foreach (var (label, at) in new[] { ("a", x + 0x50), ("b", x + 0x58) })
            {
                var p = Rsf.Truth.PxIds.P(at);
                if (!Mem(o, label, p, 0x600)) continue;
                for (int i = 0; i < 0x600; i += 8)
                {
                    var q = Rsf.Truth.PxIds.P(p + i);
                    if (q == 0 || (q & 3) != 0 || System.Math.Abs(q - p) > (1L << 30) || !seen.Add(q) || k >= 32) continue;
                    Mem(o, "p" + k++ + "@" + label + "+" + i.ToString("x"), q, 0x600);
                }
            }
        }

        /// Every 8-aligned word in the process's writable mappings equal to `actor` (PxVehicleWheels::mActor among them;
        /// the vehicle, its sim data and its constraint shader are one allocation): `  vmem s<i> <hit−0x100> <0x900 bytes>`.
        internal static void Scan(TextWriter o, long actor)
        {
            int hits = 0;
            foreach (var line in File.ReadAllLines("/proc/self/maps"))
            {
                var t = line.Split(new[] { ' ' }, System.StringSplitOptions.RemoveEmptyEntries);
                if (t.Length < 2 || t[1] != "rw-p" || (t.Length > 5 && t[5].StartsWith("/"))) continue;
                var r = t[0].Split('-');
                long lo = System.Convert.ToInt64(r[0], 16), hi = System.Convert.ToInt64(r[1], 16);
                if (hi - lo > (1L << 31)) continue;
                for (long at = lo; at < hi && hits < 24; at += 1 << 20)
                {
                    var n = (int)System.Math.Min(1 << 20, hi - at);
                    var b = Rsf.Truth.PxIds.Bytes(at, n);
                    if (b == null) continue;
                    for (int i = 0; i + 8 <= n && hits < 24; i += 8)
                        if (System.BitConverter.ToInt64(b, i) == actor)
                            Mem(o, "s" + hits++, at + i - 0x100, 0x900);
                }
            }
            o.WriteLine("  vmem scan " + actor.ToString("x") + " hits " + hits);
        }

        private static bool Mem(TextWriter o, string label, long at, int n)
        {
            var b = Rsf.Truth.PxIds.Bytes(at, n);
            if (b == null) { o.WriteLine("  vmem " + label + " " + at.ToString("x") + " -"); return false; }
            var sb = new StringBuilder(n * 3).Append("  vmem ").Append(label).Append(' ').Append(at.ToString("x"));
            for (int i = 0; i < n; i += 4) sb.Append(' ').Append(System.BitConverter.ToUInt32(b, i).ToString("x8"));
            o.WriteLine(sb.ToString());
            return true;
        }

        private static string Path(Transform t, Transform root)
        {
            var p = t.name;
            for (var x = t.parent; x != null && x != root; x = x.parent) p = x.name + "/" + p;
            return p;
        }

        private static string B(float f) => ((uint)System.BitConverter.SingleToInt32Bits(f)).ToString("x8", CultureInfo.InvariantCulture);
        private static StringBuilder F(this StringBuilder sb, float f) => sb.Append(' ').Append(B(f));
        private static StringBuilder V(this StringBuilder sb, Vector3 v) => sb.F(v.x).F(v.y).F(v.z);
        private static StringBuilder Q(this StringBuilder sb, Quaternion q) => sb.F(q.x).F(q.y).F(q.z).F(q.w);
    }
}
