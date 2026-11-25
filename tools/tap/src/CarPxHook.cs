using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// CarShapesTap's call log: a car actor's vtable is swapped for a copy whose mass-frame setters log each call
    /// as `px <name> <actor> args… b2w … cm …` (before) and `px <name> done b2w … inv … cm …` (after), then run the
    /// original. Slots (NpRigidDynamic, build 26139947): +0xa0 setGlobalPose(pose, wake), +0xd8 setCMassLocalPose(pose),
    /// +0xe8 setMass(f32), +0x100 setMassSpaceInertiaTensor(vec3). Answers what Unity's sync writes when the
    /// automatic inertia is re-derived (research/vehicles/car-sim.md § Push 4).
    /// </summary>
    internal static class CarPxHook
    {
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void PoseWakeFn(IntPtr self, IntPtr pose, byte wake);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void PtrFn(IntPtr self, IntPtr arg);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void FloatFn(IntPtr self, float arg);

        private const int VtBytes = 0x300;
        private static readonly Dictionary<long, IntPtr> Hooked = new Dictionary<long, IntPtr>();
        private static Action<string> _log;
        private static PoseWakeFn _setPose, _setPoseOrig;
        private static PtrFn _setCmass, _setCmassOrig, _setInertia, _setInertiaOrig;
        private static FloatFn _setMass, _setMassOrig;

        /// Swaps `actor`'s vtable once; every NpRigidDynamic shares one, so the originals are taken from the first.
        internal static void Hook(long actor, Action<string> log)
        {
            if (Hooked.ContainsKey(actor)) return;
            _log = log;
            var vt = PxIds.P(actor);
            if (_setPoseOrig == null)
            {
                _setPoseOrig = Orig<PoseWakeFn>(vt, 0xa0);
                _setCmassOrig = Orig<PtrFn>(vt, 0xd8);
                _setMassOrig = Orig<FloatFn>(vt, 0xe8);
                _setInertiaOrig = Orig<PtrFn>(vt, 0x100);
                _setPose = (s, p, w) => Around(s, "setGlobalPose", p, 7, " wake " + w, () => _setPoseOrig(s, p, w));
                _setCmass = (s, p) => Around(s, "setCMassLocalPose", p, 7, "", () => _setCmassOrig(s, p));
                _setMass = (s, m) => Around(s, "setMass " + ((uint)BitConverter.SingleToInt32Bits(m)).ToString("x8"), IntPtr.Zero, 0, "", () => _setMassOrig(s, m));
                _setInertia = (s, v) => Around(s, "setMassSpaceInertiaTensor", v, 3, "", () => _setInertiaOrig(s, v));
            }
            var copy = Marshal.AllocHGlobal(VtBytes);
            var bytes = new byte[VtBytes];
            Marshal.Copy((IntPtr)vt, bytes, 0, VtBytes);
            Marshal.Copy(bytes, 0, copy, VtBytes);
            Marshal.WriteIntPtr(copy, 0xa0, Marshal.GetFunctionPointerForDelegate(_setPose));
            Marshal.WriteIntPtr(copy, 0xd8, Marshal.GetFunctionPointerForDelegate(_setCmass));
            Marshal.WriteIntPtr(copy, 0xe8, Marshal.GetFunctionPointerForDelegate(_setMass));
            Marshal.WriteIntPtr(copy, 0x100, Marshal.GetFunctionPointerForDelegate(_setInertia));
            Marshal.WriteIntPtr((IntPtr)actor, copy);
            Hooked[actor] = copy;
        }

        private static T Orig<T>(long vt, int slot) where T : Delegate =>
            (T)Marshal.GetDelegateForFunctionPointer((IntPtr)PxIds.P(vt + slot), typeof(T));

        private static void Around(IntPtr self, string name, IntPtr arg, int words, string extra, Action call)
        {
            var a = self.ToInt64();
            var sb = new StringBuilder(256).Append("px ").Append(name).Append(' ').Append(a.ToString("x"));
            if (words > 0) Words(sb, " arg", arg.ToInt64(), words);
            sb.Append(extra);
            Words(sb, " b2w", a + 0x140, 7);
            Words(sb, " cm", a + 0xb0, 7);
            _log(sb.ToString());
            call();
            sb.Clear().Append("px ").Append(name).Append(" done");
            Words(sb, " b2w", a + 0x140, 7);
            Words(sb, " inv", a + 0x100, 4);
            Words(sb, " cm", a + 0xb0, 7);
            _log(sb.ToString());
        }

        private static void Words(StringBuilder sb, string tag, long at, int n)
        {
            sb.Append(tag);
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)PxIds.U(at + 4 * i)).ToString("x8"));
        }
    }
}
