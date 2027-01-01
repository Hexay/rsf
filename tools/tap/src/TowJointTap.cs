using System;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using HarmonyLib;
using Rsf.Truth;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_TOW=1: towjoint.txt, a towing horse's joint after each of its fixed steps, f32 and raw words as hex. `tow <horse id>
    /// <fixedTime>`, both poses and velocities, the ConfigurableJoint's forces, then RamJointTap's `joint d6` (data words), `jobj`
    /// (the joint, mLocalPose at +0x28) and `jcon` (NpConstraint) lines. The PxJoint is the pointer in the native joint whose
    /// object has the D6 vtable (docs/net/TAP.md).
    /// </summary>
    internal static class TowJointTap
    {
        private const long D6Got = 0x222d940;
        private static StreamWriter _out;
        private static long _vtable;
        private static readonly FieldInfo Attachment = AccessTools.Field(typeof(RidableHorse), "towingAttachment");
        private static readonly FieldInfo Joint = AccessTools.Field(typeof(TowingAttachment<RidableHorse>), "_towingJoint");

        public static void Arm(Harmony h, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_TOW") != "1") return;
            _out = new StreamWriter(Path.Combine(dir, "towjoint.txt")) { AutoFlush = true };
            h.Patch(AccessTools.Method(typeof(RidableHorse), "VehicleFixedUpdate"), postfix: new HarmonyMethod(typeof(TowJointTap), nameof(Fixed)));
            Debug.Log("[rsf-tap] tow joint: on");
        }

        private static string H(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0).ToString("x8");
        private static string H(Vector3 v) => $"{H(v.x)},{H(v.y)},{H(v.z)}";
        private static string H(Quaternion q) => $"{H(q.x)},{H(q.y)},{H(q.z)},{H(q.w)}";
        private static string Body(Rigidbody b) =>
            $"{H(b.position)};{H(b.rotation)} v={H(b.velocity)} w={H(b.angularVelocity)} m={H(b.mass)} kin={b.isKinematic} slp={b.IsSleeping()}";

        private static void Fixed(RidableHorse __instance)
        {
            try
            {
                var at = Attachment.GetValue(__instance);
                var j = at == null ? null : (ConfigurableJoint)Joint.GetValue(at);
                if (j == null) return;
                _out.WriteLine($"tow {__instance.net.ID.Value} {H(Time.fixedTime)} a={Body(j.GetComponent<Rigidbody>())} b={Body(j.connectedBody)}"
                    + $" break={H(j.breakForce)} swap={j.swapBodies} force={H(j.currentForce)} torque={H(j.currentTorque)}");
                var px = PxJoint(j);
                if (px == 0) { _out.WriteLine("  no D6 joint"); return; }
                Words("joint d6", PxIds.P(px + 0x68), 0x1e0);
                Words("jobj", px, 0x70);
                Words("jcon", PxIds.P(px + 0x60), 0xa0);
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] tow joint: " + ex); }
        }

        private static long PxJoint(ConfigurableJoint j)
        {
            if (_vtable == 0) _vtable = PxIds.P(PlayerBase() + D6Got) + 0x10;
            var native = PxIds.Native(j);
            for (var at = native; at < native + 0x200; at += 8)
            {
                var p = PxIds.P(at);
                if (p != 0 && PxIds.P(p) == _vtable) return p;
            }
            return 0;
        }

        private static long PlayerBase()
        {
            foreach (var l in File.ReadLines("/proc/self/maps"))
                if (l.EndsWith("UnityPlayer.so")) return Convert.ToInt64(l.Substring(0, l.IndexOf('-')), 16);
            return 0;
        }

        private static void Words(string label, long at, int n)
        {
            var b = PxIds.Bytes(at, n);
            var sb = new StringBuilder("  ").Append(label);
            for (var i = 0; b != null && i < n; i += 4) sb.Append(' ').Append(BitConverter.ToUInt32(b, i).ToString("x8", CultureInfo.InvariantCulture));
            _out.WriteLine(sb.ToString());
        }
    }
}
