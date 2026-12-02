using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Rsf.Truth;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// A PxRigidActor's shapes read through its own vtable as UnityPlayer.so's slot 0x28 does (build 26139947: actor
    /// +0xb8 getNbShapes, +0xc0 getShapes; shape +0xa0 getLocalPose, +0x50 getGeometry), and `Record`, the
    /// `rigidBody.PxShapes` probe words one shape answers (see ProbePx).
    /// </summary>
    internal static class PxShapes
    {
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate uint NbShapesFn(IntPtr self);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate uint GetShapesFn(IntPtr self, IntPtr buf, uint size, uint start);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate IntPtr SretFn(IntPtr ret, IntPtr self);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void MassInfoFn(IntPtr self, IntPtr mass, IntPtr inertia, IntPtr com);

        internal const int GeomWords = 12;
        private static readonly IntPtr Buf = Marshal.AllocHGlobal(512);

        /// The shapes in getShapes order, fetched 8 at a time as slot 0x28 does.
        internal static long[] List(long actor)
        {
            var nb = Fn<NbShapesFn>(actor, 0xb8)((IntPtr)actor);
            var shapes = new long[nb];
            for (uint start = 0; start < nb;)
            {
                var got = Fn<GetShapesFn>(actor, 0xc0)((IntPtr)actor, Buf, 8, start);
                if (got == 0) break;
                for (int i = 0; i < got; i++) shapes[start + i] = Marshal.ReadInt64(Buf, 8 * i);
                start += got;
            }
            return shapes;
        }

        /// The first `words` u32s an sret vfunc at `slot` of `obj` returns.
        internal static uint[] Sret(long obj, int slot, int words)
        {
            Fn<SretFn>(obj, slot)(Buf, (IntPtr)obj);
            var w = new uint[words];
            for (int i = 0; i < words; i++) w[i] = (uint)Marshal.ReadInt32(Buf, 4 * i);
            return w;
        }

        /// The geometry holder's convex mesh (word 0 == 4: PxConvexMeshGeometry, mesh pointer at +0x20).
        internal static long ConvexMesh(uint[] geom) => geom[0] == 4 ? (long)geom[8] | (long)geom[9] << 32 : 0;

        /// Gu::ConvexHullData (mesh +0x20) getHullVertices: after the mNbPolygons (+0x47) 20-byte HullPolygonData at
        /// mPolygons (+0x48).
        internal static long HullVertices(long mesh) => PxIds.P(mesh + 0x48) + 20 * ((PxIds.U(mesh + 0x44) >> 24) & 0xff);

        /// `type, shape flags (+0x138, PxShapeFlags), local pose (q xyzw, p xyz)`, then sphere `radius`, capsule
        /// `radius halfHeight`, box `half xyz`, convex `flags, scale xyz, scale rotation xyzw, hull center xyz, extents
        /// xyz, mass, inertia (9, column-major), centre of mass xyz (the mesh's getMassInformation, +0x68), n, n vertices
        /// xyz`; other types end after the pose. u32 words as f32 bits.
        internal static float[] Record(long shape)
        {
            var flags = Sret(shape, 0x138, 1)[0] & 0xff;
            var pose = Sret(shape, 0xa0, 7);
            var geom = Sret(shape, 0x50, GeomWords);
            var w = new List<uint> { geom[0], flags };
            w.AddRange(pose);
            switch (geom[0])
            {
                case 0: w.Add(geom[1]); break;
                case 2: w.Add(geom[1]); w.Add(geom[2]); break;
                case 3: w.Add(geom[1]); w.Add(geom[2]); w.Add(geom[3]); break;
                case 4:
                    var mesh = ConvexMesh(geom);
                    w.Add(geom[10] & 0xff);
                    for (int i = 1; i <= 7; i++) w.Add(geom[i]);
                    for (int i = 0; i < 6; i++) w.Add((uint)PxIds.U(mesh + 0x20 + 4 * i));
                    Fn<MassInfoFn>(mesh, 0x68)((IntPtr)mesh, Buf, Buf + 16, Buf + 64);
                    w.Add((uint)Marshal.ReadInt32(Buf));
                    for (int i = 0; i < 9; i++) w.Add((uint)Marshal.ReadInt32(Buf, 16 + 4 * i));
                    for (int i = 0; i < 3; i++) w.Add((uint)Marshal.ReadInt32(Buf, 64 + 4 * i));
                    var nv = (uint)PxIds.U(mesh + 0x44) >> 16 & 0xff;
                    var verts = HullVertices(mesh);
                    w.Add(nv);
                    for (int i = 0; i < 3 * nv; i++) w.Add((uint)PxIds.U(verts + 4 * i));
                    break;
            }
            var f = new float[w.Count];
            for (int i = 0; i < f.Length; i++) f[i] = BitConverter.Int32BitsToSingle((int)w[i]);
            return f;
        }

        /// Per shape in getShapes order, the Collider its userData (+0x10) names: `owner net id (lo, hi), kind (1 box,
        /// 2 sphere, 3 capsule, 4 mesh, 0 other), center xyz, n, n levels (local position xyz, rotation xyzw, scale
        /// xyz)` from below the owning BaseEntity's transform down to the collider's, root first, then its module
        /// conditionals holding it: m, then m × (index, order) (`Conditionals`, u32); empty when no
        /// collider under `rb` matches. What Unity re-places the shape from on a transform change.
        internal static object[] Owners(Rigidbody rb, long actor)
        {
            var cols = new Dictionary<long, Collider>();
            foreach (var c in rb.GetComponentsInChildren<Collider>(true)) cols[PxIds.Native(c)] = c;
            return Array.ConvertAll(List(actor), s => (object)(cols.TryGetValue(PxIds.P(s + 16), out var c) ? Owner(c) : new float[0]));
        }

        private static float[] Owner(Collider c)
        {
            var owner = c.GetComponentInParent<BaseEntity>();
            var id = owner?.net?.ID.Value ?? 0;
            var (kind, center) = c is BoxCollider b ? (1, b.center) : c is SphereCollider s ? (2, s.center)
                : c is CapsuleCollider k ? (3, k.center) : c is MeshCollider ? (4, Vector3.zero) : (0, Vector3.zero);
            var levels = new List<Transform>();
            for (var t = c.transform; t != null && (owner == null || t != owner.transform); t = t.parent) levels.Add(t);
            levels.Reverse();
            var w = new List<float> { Bits((uint)id), Bits((uint)(id >> 32)), Bits((uint)kind), center.x, center.y, center.z, Bits((uint)levels.Count) };
            foreach (var t in levels)
            {
                var (p, q, sc) = (t.localPosition, t.localRotation, t.localScale);
                w.AddRange(new[] { p.x, p.y, p.z, q.x, q.y, q.z, q.w, sc.x, sc.y, sc.z });
            }
            var conds = Conditionals(c, owner as BaseVehicleModule);
            w.Add(Bits((uint)(conds.Count / 2)));
            foreach (var x in conds) w.Add(Bits((uint)x));
            return w.ToArray();
        }

        /// Each index in `module.GetConditionals()` whose GameObject holds `c` (nested ones too), followed by `c`'s
        /// index in that GameObject's GetComponentsInChildren<Collider>(true).
        private static List<int> Conditionals(Collider c, BaseVehicleModule module)
        {
            var o = new List<int>();
            if (module == null) return o;
            var conds = module.GetConditionals();
            for (int k = 0; k < conds.Count; k++)
            {
                var go = conds[k].gameObject;
                if (go == null || !c.transform.IsChildOf(go.transform)) continue;
                o.Add(k);
                o.Add(Array.IndexOf(go.GetComponentsInChildren<Collider>(true), c));
            }
            return o;
        }

        private static float Bits(uint u) => BitConverter.Int32BitsToSingle((int)u);

        private static T Fn<T>(long obj, int slot) where T : Delegate =>
            (T)Marshal.GetDelegateForFunctionPointer((IntPtr)PxIds.P(PxIds.P(obj) + slot), typeof(T));
    }
}
