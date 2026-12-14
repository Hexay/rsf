using System;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// Probe path steps `Px*` on a Rigidbody: its PxRigidDynamic's raw state, which no managed member returns and the
    /// Rigidbody getters only derive from (build 26139947 layout: research/vehicles/car-sim.md § Push 3).
    /// PxBody2WorldQ / PxBody2WorldP: Sc::BodyCore body2World (core+0xc0); PxInvInertia, PxInvMass (core+0x80, +0x8c);
    /// PxLinAcc, PxAngAcc, PxLinDv, PxAngDv: the SimStateData accumulators (core+0xb0 → +0, +0x10, +0x20, +0x30;
    /// zero without one, as the +0x1f0…+0x208 vfuncs answer); PxShapes: every shape in getShapes order as
    /// PxShapes.Record words; PxShapeOwners: each shape's collider as PxShapes.Owners words. Unrecorded when the actor
    /// is not found.
    /// </summary>
    internal static class ProbePx
    {
        private const int Core = 0x80;

        internal static Func<object, object> Getter(Type type, string name)
        {
            if (!typeof(Rigidbody).IsAssignableFrom(type) || !name.StartsWith("Px", StringComparison.Ordinal)) return null;
            switch (name)
            {
                case "PxBody2WorldQ": return o => At(o, a => Q(a + Core + 0xc0));
                case "PxBody2WorldP": return o => At(o, a => V(a + Core + 0xd0));
                case "PxInvInertia": return o => At(o, a => V(a + Core + 0x80));
                case "PxInvMass": return o => At(o, a => (object)F(a + Core + 0x8c));
                case "PxLinAcc": return o => At(o, a => Sim(a, 0x0));
                case "PxAngAcc": return o => At(o, a => Sim(a, 0x10));
                case "PxLinDv": return o => At(o, a => Sim(a, 0x20));
                case "PxAngDv": return o => At(o, a => Sim(a, 0x30));
                case "PxShapes": return o => At(o, a => Array.ConvertAll(PxShapes.List(a), s => (object)PxShapes.Record(s)));
                case "PxShapeOwners": return o => At(o, a => PxShapes.Owners((Rigidbody)o, a));
                default: return null;
            }
        }

        private static object At(object o, Func<long, object> read)
        {
            // as any Rigidbody API read: sync first, so these words agree with rigidBody.position and the call's own
            // sync (AddExplosionForce's) finds nothing left to re-derive (research/vehicles/car-sim.md § Push 4)
            if (Physics.autoSyncTransforms) Physics.SyncTransforms();
            var a = o is Rigidbody rb ? PxIds.Actor(rb) : 0;
            return a == 0 ? new Unrecorded(typeof(Rigidbody), "no PhysX actor") : read(a);
        }

        private static object Sim(long actor, int off)
        {
            var s = PxIds.P(actor + Core + 0xb0);
            // +0x1f == 1: the kinematic SimStateData, which the vfuncs read as no accumulators
            return s == 0 || (PxIds.U(s + 0x1c) >> 24 & 0xff) == 1 ? Vector3.zero : V(s + off);
        }

        private static float F(long addr) => BitConverter.Int32BitsToSingle((int)PxIds.U(addr));

        private static Vector3 V(long addr) => new Vector3(F(addr), F(addr + 4), F(addr + 8));

        private static Quaternion Q(long addr) => new Quaternion(F(addr), F(addr + 4), F(addr + 8), F(addr + 12));
    }
}
