using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Rsf.Standin
{
    /// rsf_plugins::PhysicsQuery (crates/rsf-plugins/src/queries.rs); RsfHost passes it as is.
    [StructLayout(LayoutKind.Sequential)]
    public struct PhysicsQuery
    {
        public const byte Ray = 0, SphereCast = 1, Sphere = 2, Capsule = 3, Box = 4;
        public byte Kind, All;
        public int Mask;
        public float Ox, Oy, Oz, Dx, Dy, Dz;
        public float Qx, Qy, Qz, Qw;
        public float Radius, Max;
    }

    /// rsf_plugins::PhysicsHit.
    [StructLayout(LayoutKind.Sequential)]
    public struct PhysicsHit
    {
        public const byte Terrain = 0, Static = 1, Entity = 2, Water = 3;
        public float Px, Py, Pz, Nx, Ny, Nz;
        public float Distance;
        public int Triangle, Layer;
        public byte Collider;
        public ulong Id;
    }

    /// rsf_plugins::NavHit.
    [StructLayout(LayoutKind.Sequential)]
    public struct NavHit
    {
        public float Px, Py, Pz, Nx, Ny, Nz;
        public float Distance;
        public int Mask;
    }

    /// The server's physics and navmesh as `Physics`/`PhysicsScene`/`NavMesh` see them (Physics.cs).
    public static class RsfPhysics
    {
        /// Set by RsfHost: a query's hits (none without a world).
        public static Func<PhysicsQuery, PhysicsHit[]> Query = _ => Array.Empty<PhysicsHit>();
        public static Func<Vector3, float, int, NavHit?> NavSample = (_, _, _) => null;
        /// An entity proxy by net id (RsfHost: Entities.Find).
        public static Func<ulong, Component> Entity = _ => null;

        static readonly Dictionary<(byte, ulong), Collider> byKey = new();
        static readonly List<Collider> byHandle = new() { null };
        static readonly Dictionary<Collider, int> handles = new();

        public static PhysicsHit[] Cast(byte kind, Vector3 o, Vector3 dir, float radius, float max, int mask, bool all) =>
            Query(new PhysicsQuery { Kind = kind, All = all ? (byte)1 : (byte)0, Mask = mask, Ox = o.x, Oy = o.y, Oz = o.z, Dx = dir.x, Dy = dir.y, Dz = dir.z, Radius = radius, Max = max });

        public static PhysicsHit[] Overlap(byte kind, Vector3 a, Vector3 b, Quaternion q, float radius, int mask, bool all) =>
            Query(new PhysicsQuery { Kind = kind, All = all ? (byte)1 : (byte)0, Mask = mask, Ox = a.x, Oy = a.y, Oz = a.z, Dx = b.x, Dy = b.y, Dz = b.z, Qx = q.x, Qy = q.y, Qz = q.z, Qw = q.w, Radius = radius });

        public static RaycastHit ToRaycastHit(in PhysicsHit h) => new()
        {
            m_Point = new Vector3(h.Px, h.Py, h.Pz),
            m_Normal = new Vector3(h.Nx, h.Ny, h.Nz),
            m_Distance = h.Distance,
            m_FaceID = unchecked((uint)h.Triangle),
            m_Collider = EntityId.From(Handle(ColliderOf(h))),
        };

        public static Collider ColliderOf(in PhysicsHit h)
        {
            var key = (h.Collider, h.Id);
            if (h.Collider == PhysicsHit.Entity)
            {
                var owner = Entity(h.Id);
                if (owner == null) return null;
                if (byKey.TryGetValue(key, out var c) && c.gameObject == owner.gameObject && !c.rsfDestroyed) return c;
                if (owner.gameObject.layer == 0) owner.gameObject.layer = h.Layer;
                return byKey[key] = (Collider)owner.gameObject.Attach((Component)Proxy.Create(typeof(MeshCollider)));
            }
            if (byKey.TryGetValue(key, out var known)) return known;
            var type = h.Collider == PhysicsHit.Terrain ? typeof(TerrainCollider) : typeof(MeshCollider);
            var go = new GameObject(h.Collider == PhysicsHit.Terrain ? "Terrain" : "") { layer = h.Layer };
            return byKey[key] = (Collider)go.Attach((Component)Proxy.Create(type));
        }

        static int Handle(Collider c)
        {
            if (c == null) return 0;
            if (handles.TryGetValue(c, out var h)) return h;
            byHandle.Add(c);
            return handles[c] = byHandle.Count - 1;
        }

        public static Collider ByHandle(int handle) => handle > 0 && handle < byHandle.Count ? byHandle[handle] : null;

        /// Fills a NonAlloc buffer; how many were written.
        public static int Fill<T>(PhysicsHit[] hits, T[] results, Func<PhysicsHit, T> map)
        {
            if (results == null) return 0;
            int n = Math.Min(hits.Length, results.Length);
            for (int i = 0; i < n; i++) results[i] = map(hits[i]);
            return n;
        }
    }
}
