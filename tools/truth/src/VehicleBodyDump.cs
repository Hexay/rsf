using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// vehiclebodies.json: per PlayerHelicopter, Bike, RidableHorse, BatteringRam and MagnetCrane prefab its joint count, its colliders in
    /// `GetComponentsInChildren&lt;Collider&gt;(true)` order (CarBodyDump's record, wheels included) and, from one
    /// instance spawned at the origin and killed at once, the Rigidbody after ServerInit (its COM/inertia overrides:
    /// BaseHelicopter.com, ScrapTransportHelicopter's inertiaTensor, RidableHorse's centreOfMassTransform): mass,
    /// centerOfMass, inertiaTensor, inertiaTensorRotation, drag, angularDrag, sleepThreshold, maxAngularVelocity,
    /// solver iterations, isKinematic, as f32 bits. research/vehicles/vehicle-bodies.md.
    /// </summary>
    internal static class VehicleBodyDump
    {
        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        public static void Bodies(Out o)
        {
            var prefabs = Out.Obj();
            var origin = new Vector3(0f, TerrainMeta.HeightMap != null ? TerrainMeta.HeightMap.GetHeight(Vector3.zero) + 50f : 50f, 0f);
            foreach (var kv in Game.Entities())
            {
                var go = Game.Prefab(kv.Key);
                if (go == null) continue;
                var ent = go.GetComponent<BaseEntity>();
                if (!(ent is PlayerHelicopter) && !(ent is Bike) && !(ent is RidableHorse) && !(ent is BatteringRam) && !(ent is MagnetCrane)) continue;
                var cols = new List<object>();
                foreach (var c in go.GetComponentsInChildren<Collider>(true)) cols.Add(CarBodyDump.Collider(c, go.transform));
                var rec = Out.Obj();
                rec["type"] = ent.GetType().Name;
                rec["colliders"] = cols;
                rec["live"] = Live(kv.Key, origin);
                var hinges = new List<object>();
                foreach (var j in go.GetComponentsInChildren<HingeJoint>(true)) hinges.Add(Hinge(j, go.transform));
                if (hinges.Count > 0) rec["hinges"] = hinges;
                rec["joints"] = go.GetComponentsInChildren<Joint>(true).Length;
                prefabs[kv.Key.ToLowerInvariant()] = rec;
            }
            Debug.Log($"[rsf-truth] vehiclebodies: {prefabs.Count} prefabs");
            o.Write("vehiclebodies.json", prefabs, prefabs.Count);
        }

        /// A HingeJoint as authored (a BatteringRam's door): bodies by path, frames, limits, spring, motor, as f32 bits.
        private static SortedDictionary<string, object> Hinge(HingeJoint j, Transform root)
        {
            var k = Out.Obj();
            k["path"] = VehicleDump.Path(j.transform, root);
            k["connectedBody"] = j.connectedBody != null ? VehicleDump.Path(j.connectedBody.transform, root) : null;
            k["levels"] = HeliDump.ChainOf(j.transform, root);
            k["anchor"] = V(j.anchor);
            k["axis"] = V(j.axis);
            k["connectedAnchor"] = V(j.connectedAnchor);
            k["autoConfigureConnectedAnchor"] = j.autoConfigureConnectedAnchor;
            k["useLimits"] = j.useLimits;
            k["limits"] = new List<object> { H(j.limits.min), H(j.limits.max), H(j.limits.bounciness), H(j.limits.bounceMinVelocity), H(j.limits.contactDistance) };
            k["extendedLimits"] = j.extendedLimits;
            k["useSpring"] = j.useSpring;
            k["spring"] = new List<object> { H(j.spring.spring), H(j.spring.damper), H(j.spring.targetPosition) };
            k["useMotor"] = j.useMotor;
            k["motor"] = new List<object> { H(j.motor.targetVelocity), H(j.motor.force), j.motor.freeSpin };
            k["useAcceleration"] = j.useAcceleration;
            k["breakForce"] = H(j.breakForce);
            k["breakTorque"] = H(j.breakTorque);
            k["enableCollision"] = j.enableCollision;
            k["enablePreprocessing"] = j.enablePreprocessing;
            k["massScale"] = H(j.massScale);
            k["connectedMassScale"] = H(j.connectedMassScale);
            return k;
        }

        private static SortedDictionary<string, object> Body(Rigidbody rb)
        {
            var rec = Out.Obj();
            rec["mass"] = H(rb.mass);
            rec["centerOfMass"] = V(rb.centerOfMass);
            rec["inertiaTensor"] = V(rb.inertiaTensor);
            rec["inertiaTensorRotation"] = Q(rb.inertiaTensorRotation);
            rec["drag"] = H(rb.linearDamping);
            rec["angularDrag"] = H(rb.angularDamping);
            rec["sleepThreshold"] = H(rb.sleepThreshold);
            rec["maxAngularVelocity"] = H(rb.maxAngularVelocity);
            rec["solverIterations"] = rb.solverIterations;
            rec["solverVelocityIterations"] = rb.solverVelocityIterations;
            rec["isKinematic"] = rb.isKinematic;
            rec["automaticCenterOfMass"] = rb.automaticCenterOfMass;
            rec["automaticInertiaTensor"] = rb.automaticInertiaTensor;
            return rec;
        }

        private static SortedDictionary<string, object> Live(string path, Vector3 origin)
        {
            var e = GameManager.server.CreateEntity(path, origin, Quaternion.identity);
            if (e == null) return null;
            e.Spawn();
            var rec = Out.Obj();
            // other Rigidbodies under the entity (a ram's door), keyed by path
            var others = Out.Obj();
            foreach (var o in e.GetComponentsInChildren<Rigidbody>(true))
                if (o.gameObject != e.gameObject) others[VehicleDump.Path(o.transform, e.transform)] = Body(o);
            if (others.Count > 0) rec["bodies"] = others;
            var rb = e.GetComponent<Rigidbody>();
            if (rb != null)
                foreach (var kv in Body(rb)) rec[kv.Key] = kv.Value;
            if (!e.IsDestroyed) e.Kill();
            return rec;
        }
    }
}
