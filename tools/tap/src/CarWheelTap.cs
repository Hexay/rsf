using System.Collections.Generic;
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
    /// results), and Unity's live PxVehicleNoDrive (research/vehicles/wheelcollider.md): `  vsim <addr> <words>` once
    /// (PxVehicleWheels4SimData), `  vdyn <addr> <words>` each step (PxVehicleWheels4DynData, before this step's update).
    /// </summary>
    internal static class CarWheelTap
    {
        internal static bool On => System.Environment.GetEnvironmentVariable("RSF_TAP_CAR_PX_VEL") == "1";

        /// `rb`'s own WheelColliders under `car` (a ram's door wheels belong to the door's Rigidbody).
        private static WheelCollider[] Wheels(Component car, Rigidbody rb) =>
            System.Array.FindAll(car.GetComponentsInChildren<WheelCollider>(true), w => w.attachedRigidbody == rb);

        internal static void Write(TextWriter o, Component car, Rigidbody rb, bool setup)
        {
            var wheels = Wheels(car, rb);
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

        private static readonly Dictionary<long, long> Vehicles = new Dictionary<long, long>();

        /// Each fixed step: finds the car's PxVehicleNoDrive once (`Find`), then dumps its dyn data (first block of 4 wheels).
        internal static void Memory(TextWriter o, Component car, Rigidbody rb)
        {
            if (rb == null || Wheels(car, rb).Length == 0) return;
            var actor = Rsf.Truth.PxIds.Actor(rb);
            if (actor == 0) return;
            if (!Vehicles.TryGetValue(actor, out var v))
            {
                v = Find(actor);
                Vehicles[actor] = v;
                o.WriteLine("  vveh " + actor.ToString("x") + " " + v.ToString("x"));
                if (v != 0) Mem(o, "vsim", Rsf.Truth.PxIds.P(v + 0x30), 944);
            }
            // 0x400: the dyn data, then the block's constraint shader (sticky-tyre and suspension-limit rows)
            if (v != 0) Mem(o, "vdyn", Rsf.Truth.PxIds.P(v + 0x70), 0x400);
        }

        /// The PxVehicleNoDrive whose `mActor` (+0xa0) is `actor`: its mWheels4SimData (+0x30) points right after the
        /// object (+0x110), as PxVehicleNoDrive::allocate lays it out. Scans the writable anonymous mappings once.
        private static long Find(long actor)
        {
            foreach (var line in File.ReadAllLines("/proc/self/maps"))
            {
                var t = line.Split(new[] { ' ' }, System.StringSplitOptions.RemoveEmptyEntries);
                if (t.Length < 2 || t[1] != "rw-p" || (t.Length > 5 && t[5].StartsWith("/"))) continue;
                var r = t[0].Split('-');
                long lo = System.Convert.ToInt64(r[0], 16), hi = System.Convert.ToInt64(r[1], 16);
                if (hi - lo > (1L << 31)) continue;
                for (long at = lo; at < hi; at += 1 << 20)
                {
                    var n = (int)System.Math.Min(1 << 20, hi - at);
                    var b = Rsf.Truth.PxIds.Bytes(at, n);
                    if (b == null) continue;
                    for (int i = 0; i + 8 <= n; i += 8)
                    {
                        if (System.BitConverter.ToInt64(b, i) != actor) continue;
                        var v = at + i - 0xa0;
                        if (Rsf.Truth.PxIds.P(v + 0x30) == v + 0x110) return v;
                    }
                }
            }
            return 0;
        }

        private static bool Mem(TextWriter o, string label, long at, int n)
        {
            var b = Rsf.Truth.PxIds.Bytes(at, n);
            if (b == null) { o.WriteLine("  " + label + " " + at.ToString("x") + " -"); return false; }
            var sb = new StringBuilder(n * 3).Append("  ").Append(label).Append(' ').Append(at.ToString("x"));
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
