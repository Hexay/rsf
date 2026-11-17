using System;
using System.Linq;
using Rsf.Standin;
using Q = Rsf.Standin.PhysicsQuery;

// The engine's query externs over the server's physics (RsfPhysics); vanilla's public overloads run on
// top of them. Triggers are never in the server's world, so QueryTriggerInteraction has no effect.
namespace UnityEngine
{
    public partial struct PhysicsScene
    {
        public static bool IsValid_Internal(PhysicsScene physicsScene) => true;
        public static bool IsEmpty_Internal(PhysicsScene physicsScene) => false;

        public static bool Internal_RaycastTest(PhysicsScene physicsScene, Ray ray, float maxDistance, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Cast(Q.Ray, ray.origin, ray.direction, 0f, maxDistance, layerMask, false).Length > 0;

        public static bool Internal_Raycast(PhysicsScene physicsScene, Ray ray, float maxDistance, ref RaycastHit hit, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            One(RsfPhysics.Cast(Q.Ray, ray.origin, ray.direction, 0f, maxDistance, layerMask, false), ref hit);

        public static int Internal_RaycastNonAlloc(PhysicsScene physicsScene, Ray ray, RaycastHit[] raycastHits, float maxDistance, int mask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Fill(RsfPhysics.Cast(Q.Ray, ray.origin, ray.direction, 0f, maxDistance, mask, true), raycastHits, h => RsfPhysics.ToRaycastHit(h));

        public static bool Query_SphereCast(PhysicsScene physicsScene, Vector3 origin, float radius, Vector3 direction, float maxDistance, ref RaycastHit hitInfo, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            One(RsfPhysics.Cast(Q.SphereCast, origin, direction, radius, maxDistance, layerMask, false), ref hitInfo);

        public static int Internal_SphereCastNonAlloc(PhysicsScene physicsScene, Vector3 origin, float radius, Vector3 direction, RaycastHit[] raycastHits, float maxDistance, int mask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Fill(RsfPhysics.Cast(Q.SphereCast, origin, direction, radius, maxDistance, mask, true), raycastHits, h => RsfPhysics.ToRaycastHit(h));

        public static int OverlapSphereNonAlloc_Internal(PhysicsScene physicsScene, Vector3 position, float radius, Collider[] results, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Fill(Colliders(RsfPhysics.Overlap(Q.Sphere, position, default, Quaternion.identity, radius, layerMask, true)), results, h => RsfPhysics.ColliderOf(h));

        public static int OverlapCapsuleNonAlloc_Internal(PhysicsScene physicsScene, Vector3 point0, Vector3 point1, float radius, Collider[] results, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Fill(Colliders(RsfPhysics.Overlap(Q.Capsule, point0, point1, Quaternion.identity, radius, layerMask, true)), results, h => RsfPhysics.ColliderOf(h));

        public static int OverlapBoxNonAlloc_Internal(PhysicsScene physicsScene, Vector3 center, Vector3 halfExtents, Collider[] results, Quaternion orientation, int mask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Fill(Colliders(RsfPhysics.Overlap(Q.Box, center, halfExtents, orientation, 0f, mask, true)), results, h => RsfPhysics.ColliderOf(h));

        public static bool One(Rsf.Standin.PhysicsHit[] hits, ref RaycastHit hit)
        {
            if (hits.Length == 0) return false;
            hit = RsfPhysics.ToRaycastHit(hits[0]);
            return true;
        }

        /// Overlaps list a collider once even when the server's split it into parts.
        internal static Rsf.Standin.PhysicsHit[] Colliders(Rsf.Standin.PhysicsHit[] hits) =>
            hits.Where(h => RsfPhysics.ColliderOf(h) != null).GroupBy(h => (h.Collider, h.Id)).Select(g => g.First()).ToArray();
    }

    public static partial class Physics
    {
        public static PhysicsScene defaultPhysicsScene => default;

        public static RaycastHit[] Internal_RaycastAll(PhysicsScene physicsScene, Ray ray, float maxDistance, int mask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Cast(Q.Ray, ray.origin, ray.direction, 0f, maxDistance, mask, true).Select(h => RsfPhysics.ToRaycastHit(h)).ToArray();

        public static RaycastHit[] Query_SphereCastAll(PhysicsScene physicsScene, Vector3 origin, float radius, Vector3 direction, float maxDistance, int mask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Cast(Q.SphereCast, origin, direction, radius, maxDistance, mask, true).Select(h => RsfPhysics.ToRaycastHit(h)).ToArray();

        public static Collider[] OverlapSphere_Internal(PhysicsScene physicsScene, Vector3 position, float radius, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            Overlap(Q.Sphere, position, default, Quaternion.identity, radius, layerMask);

        public static Collider[] OverlapCapsule_Internal(PhysicsScene physicsScene, Vector3 point0, Vector3 point1, float radius, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            Overlap(Q.Capsule, point0, point1, Quaternion.identity, radius, layerMask);

        public static Collider[] OverlapBox_Internal(PhysicsScene physicsScene, Vector3 center, Vector3 halfExtents, Quaternion orientation, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            Overlap(Q.Box, center, halfExtents, orientation, 0f, layerMask);

        public static bool CheckSphere_Internal(PhysicsScene physicsScene, Vector3 position, float radius, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Overlap(Q.Sphere, position, default, Quaternion.identity, radius, layerMask, false).Length > 0;

        public static bool CheckCapsule_Internal(PhysicsScene physicsScene, Vector3 start, Vector3 end, float radius, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Overlap(Q.Capsule, start, end, Quaternion.identity, radius, layerMask, false).Length > 0;

        public static bool CheckBox_Internal(PhysicsScene physicsScene, Vector3 center, Vector3 halfExtents, Quaternion orientation, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
            RsfPhysics.Overlap(Q.Box, center, halfExtents, orientation, 0f, layerMask, false).Length > 0;

        public static Collider[] Overlap(byte kind, Vector3 a, Vector3 b, Quaternion q, float radius, int mask) =>
            PhysicsScene.Colliders(RsfPhysics.Overlap(kind, a, b, q, radius, mask, true)).Select(h => RsfPhysics.ColliderOf(h)).ToArray();
    }

    /// Query hits are never triggers (the server's world has none).
    public partial class Collider
    {
        public bool isTrigger { get; set; }
        public bool enabled { get; set; } = true;
        public Bounds bounds => new(transform.position, Vector3.zero);
    }

    // Plugin-made trigger volumes and bodies keep their settings; the server simulates neither.
    public partial class SphereCollider
    {
        public float radius { get; set; } = 0.5f;
        public Vector3 center { get; set; }
    }

    public partial class Rigidbody
    {
        public Vector3 linearVelocity { get; set; }
        public Vector3 velocity { get => linearVelocity; set => linearVelocity = value; }
        public Vector3 angularVelocity { get; set; }
        public bool isKinematic { get; set; }
        public bool useGravity { get; set; } = true;
        public float linearDamping { get; set; }
        public float drag { get => linearDamping; set => linearDamping = value; }
        public float angularDrag { get; set; } = 0.05f;
        public float mass { get; set; } = 1f;
        public bool detectCollisions { get; set; } = true;
        public bool freezeRotation { get; set; }
        public RigidbodyConstraints constraints { get; set; }
        public CollisionDetectionMode collisionDetectionMode { get; set; }
        public RigidbodyInterpolation interpolation { get; set; }
        public float maxAngularVelocity { get; set; } = 7f;
        public Vector3 centerOfMass { get; set; }
        public Vector3 inertiaTensor { get; set; } = Vector3.one;
        public Quaternion inertiaTensorRotation { get; set; } = Quaternion.identity;
        public Vector3 position { get => transform.position; set => transform.position = value; }
        public Quaternion rotation { get => transform.rotation; set => transform.rotation = value; }
        public void MovePosition(Vector3 position) => transform.position = position;
        public void MoveRotation(Quaternion rot) => transform.rotation = rot;
        bool sleeping;
        public void Sleep() => sleeping = true;
        public void WakeUp() => sleeping = false;
        public bool IsSleeping() => sleeping;
        public void AddForce(Vector3 force) { }
        public void AddForce(Vector3 force, ForceMode mode) { }
        public void AddRelativeForce(Vector3 force) { }
        public void AddRelativeForce(Vector3 force, ForceMode mode) { }
        public void AddTorque(Vector3 torque) { }
        public void AddTorque(Vector3 torque, ForceMode mode) { }
        public void AddForceAtPosition(Vector3 force, Vector3 position) { }
        public void AddForceAtPosition(Vector3 force, Vector3 position, ForceMode mode) { }
    }

    public partial struct RaycastHit
    {
        public Collider collider => RsfPhysics.ByHandle(m_Collider.GetRawData());
        public Transform transform => collider?.transform;
        public Rigidbody rigidbody => null;
    }
}

namespace UnityEngine.AI
{
    public static partial class NavMesh
    {
        public static bool SamplePosition(Vector3 sourcePosition, out NavMeshHit hit, float maxDistance, int areaMask)
        {
            hit = default;
            if (RsfPhysics.NavSample(sourcePosition, maxDistance, areaMask) is not { } h) return false;
            hit.m_Position = new Vector3(h.Px, h.Py, h.Pz);
            hit.m_Normal = new Vector3(h.Nx, h.Ny, h.Nz);
            hit.m_Distance = h.Distance;
            hit.m_Mask = h.Mask;
            hit.m_Hit = 1;
            return true;
        }
    }
}

public partial class TriggerBase
{
    // Proxies have no colliders to set exclude layers on; keeps Awake vanilla (plugin triggers).
    public void UpdateExcludeLayers() { }
}
