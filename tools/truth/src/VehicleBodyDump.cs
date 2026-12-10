using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// vehiclebodies.json: per PlayerHelicopter, Bike and RidableHorse prefab its colliders in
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
                if (!(ent is PlayerHelicopter) && !(ent is Bike) && !(ent is RidableHorse)) continue;
                var cols = new List<object>();
                foreach (var c in go.GetComponentsInChildren<Collider>(true)) cols.Add(CarBodyDump.Collider(c, go.transform));
                var rec = Out.Obj();
                rec["type"] = ent.GetType().Name;
                rec["colliders"] = cols;
                rec["live"] = Live(kv.Key, origin);
                prefabs[kv.Key.ToLowerInvariant()] = rec;
            }
            Debug.Log($"[rsf-truth] vehiclebodies: {prefabs.Count} prefabs");
            o.Write("vehiclebodies.json", prefabs, prefabs.Count);
        }

        private static SortedDictionary<string, object> Live(string path, Vector3 origin)
        {
            var e = GameManager.server.CreateEntity(path, origin, Quaternion.identity);
            if (e == null) return null;
            e.Spawn();
            var rec = Out.Obj();
            var rb = e.GetComponent<Rigidbody>();
            if (rb != null)
            {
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
            }
            if (!e.IsDestroyed) e.Kill();
            return rec;
        }
    }
}
