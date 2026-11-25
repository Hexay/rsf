using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Rsf.Truth;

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

        /// `type, local pose (q xyzw, p xyz)`, then sphere `radius`, capsule `radius halfHeight`, box `half xyz`,
        /// convex `flags, scale xyz, scale rotation xyzw, hull center xyz, extents xyz, n, n vertices xyz`; other
        /// types end after the pose. u32 words as f32 bits.
        internal static float[] Record(long shape)
        {
            var pose = Sret(shape, 0xa0, 7);
            var geom = Sret(shape, 0x50, GeomWords);
            var w = new List<uint> { geom[0] };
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
                    var nv = (uint)PxIds.U(mesh + 0x44) >> 16 & 0xff;
                    var verts = PxIds.P(mesh + 0x48);
                    w.Add(nv);
                    for (int i = 0; i < 3 * nv; i++) w.Add((uint)PxIds.U(verts + 4 * i));
                    break;
            }
            var f = new float[w.Count];
            for (int i = 0; i < f.Length; i++) f[i] = BitConverter.Int32BitsToSingle((int)w[i]);
            return f;
        }

        private static T Fn<T>(long obj, int slot) where T : Delegate =>
            (T)Marshal.GetDelegateForFunctionPointer((IntPtr)PxIds.P(PxIds.P(obj) + slot), typeof(T));
    }
}
