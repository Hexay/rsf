using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// carbodies.json: per entity prefab under assets/content/vehicles/modularcar/ (and the modularcar seats and camper
    /// deployables), every Collider of the prefab in
    /// `GetComponentsInChildren&lt;Collider&gt;(true)` order, the order Unity attaches a hierarchy's shapes to a car's
    /// Rigidbody (research/vehicles/car-sim.md § d2). Per collider: path, type, `enabled`, `active` (every GameObject
    /// from the collider's up to, not including, the root active: the stored prefab root is inactive), isTrigger, layer,
    /// the local pose chain below the root, and the shape's parameters (f32 bits): box center/size, sphere
    /// center/radius, capsule center/radius/height/direction, mesh convex + name, wheel center/radius/mass/suspension
    /// (distance, spring, damper, target)/forceAppPointDistance/wheelDampingRate/both friction curves. Per prefab also AddMass's inputs:
    /// `rigidbodyMass` (a chassis), `mass` (a module), `centreOfMass`.
    /// </summary>
    internal static class CarBodyDump
    {
        private const string Root = "assets/content/vehicles/modularcar/";
        private const string Seats = "assets/prefabs/vehicle/seats/modularcar";

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        public static void Bodies(Out o)
        {
            var prefabs = Out.Obj();
            foreach (var kv in Game.Entities())
            {
                var path = kv.Key.ToLowerInvariant();
                // a camper's deployables (bbq.campermodule) parent into the car and attach their colliders too
                var camper = path.EndsWith(".campermodule.prefab", StringComparison.Ordinal);
                if (!path.StartsWith(Root, StringComparison.Ordinal) && !path.StartsWith(Seats, StringComparison.Ordinal) && !camper) continue;
                var go = Game.Prefab(kv.Key);
                if (go == null) continue;
                var cols = new List<object>();
                foreach (var c in go.GetComponentsInChildren<Collider>(true)) cols.Add(Collider(c, go.transform));
                var rec = Out.Obj();
                rec["colliders"] = cols;
                // AddMass's inputs: a chassis' `Mass` is its rigidBody.mass, a module's its `mass` field; both `CentreOfMass`
                // = centreOfMassTransform.localPosition
                var rb = go.GetComponent<Rigidbody>();
                if (rb != null) rec["rigidbodyMass"] = H(rb.mass);
                var vm = go.GetComponent<BaseVehicleModule>();
                if (vm != null) rec["mass"] = H(vm.Mass);
                var cm = go.GetComponent<BaseModularVehicle>() != null
                    ? HarmonyLib.AccessTools.Field(typeof(BaseModularVehicle), "centreOfMassTransform").GetValue(go.GetComponent<BaseModularVehicle>()) as Transform
                    : vm != null ? HarmonyLib.AccessTools.Field(typeof(BaseVehicleModule), "centreOfMassTransform").GetValue(vm) as Transform : null;
                if (cm != null) rec["centreOfMass"] = V(cm.localPosition);
                prefabs[path] = rec;
            }
            Debug.Log($"[rsf-truth] carbodies: {Game.Entities().Count} entities, {prefabs.Count} car prefabs");
            o.Write("carbodies.json", prefabs, prefabs.Count);
        }

        internal static SortedDictionary<string, object> Collider(Collider c, Transform root)
        {
            var k = Out.Obj();
            k["path"] = VehicleDump.Path(c.transform, root);
            k["type"] = c.GetType().Name;
            k["enabled"] = c.enabled;
            var active = true;
            for (var t = c.transform; t != null && t != root; t = t.parent) active &= t.gameObject.activeSelf;
            k["active"] = active;
            k["isTrigger"] = c.isTrigger;
            k["layer"] = c.gameObject.layer;
            k["levels"] = HeliDump.ChainOf(c.transform, root);
            switch (c)
            {
                case BoxCollider b:
                    k["center"] = V(b.center);
                    k["size"] = V(b.size);
                    break;
                case SphereCollider s:
                    k["center"] = V(s.center);
                    k["radius"] = H(s.radius);
                    break;
                case CapsuleCollider p:
                    k["center"] = V(p.center);
                    k["radius"] = H(p.radius);
                    k["height"] = H(p.height);
                    k["direction"] = p.direction;
                    break;
                case MeshCollider m:
                    k["convex"] = m.convex;
                    k["mesh"] = m.sharedMesh == null ? null : m.sharedMesh.name;
                    break;
                case WheelCollider w:
                    k["center"] = V(w.center);
                    k["radius"] = H(w.radius);
                    k["mass"] = H(w.mass);
                    k["suspensionDistance"] = H(w.suspensionDistance);
                    k["forceAppPointDistance"] = H(w.forceAppPointDistance);
                    k["wheelDampingRate"] = H(w.wheelDampingRate);
                    var sp = w.suspensionSpring;
                    k["suspensionSpring"] = new SortedDictionary<string, object>(StringComparer.Ordinal)
                        { ["spring"] = H(sp.spring), ["damper"] = H(sp.damper), ["targetPosition"] = H(sp.targetPosition) };
                    k["forwardFriction"] = Friction(w.forwardFriction);
                    k["sidewaysFriction"] = Friction(w.sidewaysFriction);
                    break;
            }
            return k;
        }

        private static SortedDictionary<string, object> Friction(WheelFrictionCurve f) =>
            new SortedDictionary<string, object>(StringComparer.Ordinal)
            {
                ["extremumSlip"] = H(f.extremumSlip), ["extremumValue"] = H(f.extremumValue),
                ["asymptoteSlip"] = H(f.asymptoteSlip), ["asymptoteValue"] = H(f.asymptoteValue), ["stiffness"] = H(f.stiffness),
            };
    }
}
