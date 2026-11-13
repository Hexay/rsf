using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// events.json: the world's `EventSchedule`s (WorldSetup loads assets/bundled/prefabs/world; they
    /// are plain GameObjects, not entities) in `allEvents` order — name, type, Key, enabled, the
    /// hour range and each `TriggeredEvent` — and `bodies`: the Rigidbody and colliders of event
    /// entities whose fall the server simulates (supply drops). Floats are hex bit patterns.
    /// </summary>
    internal static class EventDump
    {
        private static readonly string[] BodyPrefabs =
        {
            "assets/prefabs/misc/supply drop/supply_drop.prefab",
        };

        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        private static List<object> Q(Quaternion q) => new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };

        public static void Events(Out o)
        {
            var root = Out.Obj();
            var schedules = new List<object>();
            foreach (var s in EventSchedule.allEvents)
            {
                var r = Out.Obj();
                r["name"] = s.GetName();
                r["type"] = s.GetType().Name;
                r["key"] = s.Key;
                r["enabled"] = s.enabled && s.gameObject.activeInHierarchy;
                r["minHours"] = H(s.minimumHoursBetween);
                r["maxHours"] = H(s.maxmumHoursBetween);
                var events = new List<object>();
                foreach (var t in s.GetComponents<TriggeredEvent>())
                {
                    var e = Out.Obj();
                    e["type"] = t.GetType().Name;
                    if (t is TriggeredEventPrefab p)
                    {
                        e["targetPrefab"] = p.targetPrefab?.resourcePath;
                        e["shouldBroadcastSpawn"] = p.shouldBroadcastSpawn;
                        e["notificationType"] = (int)p.notificationType;
                    }
                    events.Add(e);
                }
                r["events"] = events;
                schedules.Add(r);
            }
            root["schedules"] = schedules;
            var bodies = Out.Obj();
            foreach (var path in BodyPrefabs)
            {
                var go = Game.Prefab(path);
                if (go == null) continue;
                var b = Body(go);
                Live(b, path);
                bodies[path] = b;
            }
            root["bodies"] = bodies;
            o.Write("events.json", root, schedules.Count);
        }

        internal static SortedDictionary<string, object> Body(GameObject go)
        {
            var b = Out.Obj();
            var rb = go.GetComponent<Rigidbody>();
            if (rb != null)
            {
                b["mass"] = H(rb.mass);
                b["drag"] = H(rb.drag);
                b["angularDrag"] = H(rb.angularDrag);
                b["useGravity"] = rb.useGravity;
                b["isKinematic"] = rb.isKinematic;
                b["constraints"] = (int)rb.constraints;
                b["interpolation"] = (int)rb.interpolation;
                b["collisionDetection"] = (int)rb.collisionDetectionMode;
            }
            var colliders = new List<object>();
            foreach (var c in go.GetComponentsInChildren<Collider>(true))
            {
                var r = Out.Obj();
                r["type"] = c.GetType().Name;
                r["path"] = PathOf(c.transform, go.transform);
                r["layer"] = c.gameObject.layer;
                r["isTrigger"] = c.isTrigger;
                r["enabled"] = c.enabled && c.gameObject.activeInHierarchy;
                r["position"] = V(go.transform.InverseTransformPoint(c.transform.position));
                r["rotation"] = Q(Quaternion.Inverse(go.transform.rotation) * c.transform.rotation);
                r["scale"] = V(c.transform.lossyScale);
                switch (c)
                {
                    case BoxCollider x: r["center"] = V(x.center); r["size"] = V(x.size); break;
                    case SphereCollider x: r["center"] = V(x.center); r["radius"] = H(x.radius); break;
                    case CapsuleCollider x: r["center"] = V(x.center); r["radius"] = H(x.radius); r["height"] = H(x.height); r["direction"] = x.direction; break;
                    case MeshCollider x: r["mesh"] = x.sharedMesh != null ? x.sharedMesh.name : null; r["convex"] = x.convex; break;
                }
                colliders.Add(r);
            }
            b["colliders"] = colliders;
            return b;
        }

        /// The spawned body's PhysX mass frame (`centerOfMass`, `inertiaTensorRotation`): the
        /// transform is the centre of mass's pose times its inverse, which rounds the fall.
        private static void Live(SortedDictionary<string, object> b, string path)
        {
            var ent = GameManager.server.CreateEntity(path, new Vector3(0f, 900f, 0f), Quaternion.identity);
            if (ent == null) return;
            ent.Spawn();
            var rb = ent.GetComponent<Rigidbody>();
            if (rb != null)
            {
                b["centerOfMass"] = V(rb.centerOfMass);
                b["inertiaTensorRotation"] = Q(rb.inertiaTensorRotation);
            }
            ent.Kill();
        }

        private static string PathOf(Transform t, Transform root)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Insert(0, t.name);
            return string.Join("/", parts);
        }
    }
}
