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
    /// automatic inertia is re-derived (research/vehicles/car-sim.md § Push 4). Its shapes' setLocalPose too (`HookShape`).
    /// RSF_TAP_CAR_PX_VEL=1 adds +0x140 setLinearVelocity, +0x150 setAngularVelocity, +0x178 addForce, +0x180 addTorque
    /// as `px <name> <actor> ret <UnityPlayer offset> arg x y z [mode m] wake w` (the WheelCollider spike, § d3).
    /// </summary>
    internal static class CarPxHook
    {
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void PoseWakeFn(IntPtr self, IntPtr pose, byte wake);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void PtrFn(IntPtr self, IntPtr arg);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void FloatFn(IntPtr self, float arg);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void SetLocalPoseFn(IntPtr self, IntPtr pose);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate void VecModeFn(IntPtr self, IntPtr v, int mode, byte wake);

        private const int VtBytes = 0x300;
        private static readonly Dictionary<long, IntPtr> Hooked = new Dictionary<long, IntPtr>();
        private static readonly List<Delegate> Alive = new List<Delegate>();
        private static readonly List<(int slot, IntPtr stub)> VelSlots = new List<(int, IntPtr)>();
        private static Action<string> _log;
        private static PoseWakeFn _setPose, _setPoseOrig;
        private static PtrFn _setCmass, _setCmassOrig, _setInertia, _setInertiaOrig;
        private static FloatFn _setMass, _setMassOrig;
        private static SetLocalPoseFn _setLocalOrig;
        private static IntPtr _shapeVt, _page;
        private static int _stubs;
        private static long _base;

        [StructLayout(LayoutKind.Sequential)] private struct DlInfo { public IntPtr Fname, Fbase, Sname, Saddr; }
        [DllImport("libc")] private static extern IntPtr mmap(IntPtr addr, UIntPtr len, int prot, int flags, int fd, IntPtr off);
        [DllImport("libc")] private static extern int mprotect(IntPtr addr, UIntPtr len, int prot);
        [DllImport("libc")] private static extern int dladdr(IntPtr addr, out DlInfo info);

        /// Swaps `actor`'s vtable once; every NpRigidDynamic shares one, so the originals are taken from the first.
        internal static void Hook(long actor, Action<string> log)
        {
            if (Hooked.ContainsKey(actor)) return;
            var vt = PxIds.P(actor);
            Prepare(vt, log);
            var copy = Marshal.AllocHGlobal(VtBytes);
            var bytes = new byte[VtBytes];
            Marshal.Copy((IntPtr)vt, bytes, 0, VtBytes);
            Marshal.Copy(bytes, 0, copy, VtBytes);
            Patch(copy);
            Marshal.WriteIntPtr((IntPtr)actor, copy);
            Hooked[actor] = copy;
            foreach (var shape in PxShapes.List(actor)) HookShape(shape);
        }

        /// The class's own vtable instead, so an actor still to be created logs from its first call; the result undoes it.
        internal static Action HookClass(long actor, Action<string> log)
        {
            var vt = PxIds.P(actor);
            Prepare(vt, log);
            var bytes = new byte[VtBytes];
            Marshal.Copy((IntPtr)vt, bytes, 0, VtBytes);
            var page = vt & ~4095L;
            if (mprotect((IntPtr)page, (UIntPtr)(ulong)(vt + VtBytes - page), 3) != 0) throw new InvalidOperationException("mprotect");
            Patch((IntPtr)vt);
            return () => Marshal.Copy(bytes, 0, (IntPtr)vt, VtBytes);
        }

        private static void Prepare(long vt, Action<string> log)
        {
            _log = log;
            if (_setPoseOrig == null)
            {
                Base(vt + 0xa0);
                _setPoseOrig = Orig<PoseWakeFn>(vt, 0xa0);
                _setCmassOrig = Orig<PtrFn>(vt, 0xd8);
                _setMassOrig = Orig<FloatFn>(vt, 0xe8);
                _setInertiaOrig = Orig<PtrFn>(vt, 0x100);
                _setPose = (s, p, w) => Around(s, "setGlobalPose", p, 7, " wake " + w, () => _setPoseOrig(s, p, w));
                _setCmass = (s, p) => Around(s, "setCMassLocalPose", p, 7, "", () => _setCmassOrig(s, p));
                _setMass = (s, m) => Around(s, "setMass " + ((uint)BitConverter.SingleToInt32Bits(m)).ToString("x8"), IntPtr.Zero, 0, "", () => _setMassOrig(s, m));
                _setInertia = (s, v) => Around(s, "setMassSpaceInertiaTensor", v, 3, "", () => _setInertiaOrig(s, v));
                if (Environment.GetEnvironmentVariable("RSF_TAP_CAR_PX_VEL") == "1")
                    foreach (var (slot, name, mode) in new[] { (0x140, "setLinearVelocity", false), (0x150, "setAngularVelocity", false), (0x178, "addForce", true), (0x180, "addTorque", true) })
                        VelSlots.Add((slot, VecHook(vt, slot, name, mode)));
            }
        }

        private static void Patch(IntPtr vt)
        {
            Marshal.WriteIntPtr(vt, 0xa0, Marshal.GetFunctionPointerForDelegate(_setPose));
            Marshal.WriteIntPtr(vt, 0xd8, Marshal.GetFunctionPointerForDelegate(_setCmass));
            Marshal.WriteIntPtr(vt, 0xe8, Marshal.GetFunctionPointerForDelegate(_setMass));
            Marshal.WriteIntPtr(vt, 0x100, Marshal.GetFunctionPointerForDelegate(_setInertia));
            foreach (var (slot, stub) in VelSlots) Marshal.WriteIntPtr(vt, slot, stub);
        }

        /// setLinearVelocity/setAngularVelocity (vec, wake) share addForce/addTorque's (vec, mode, wake) shape: for the
        /// former `mode` carries the wake byte and `wake` is unused.
        private static IntPtr VecHook(long vt, int slot, string name, bool hasMode)
        {
            var orig = Orig<VecModeFn>(vt, slot);
            IntPtr ret = IntPtr.Zero;
            VecModeFn hook = (s, v, m, w) =>
            {
                var sb = new StringBuilder(160).Append("px ").Append(name).Append(' ').Append(s.ToInt64().ToString("x"))
                    .Append(" ret ").Append((Marshal.ReadInt64(ret) - _base).ToString("x"));
                Words(sb, " arg", v.ToInt64(), 3);
                sb.Append(hasMode ? " mode " + m + " wake " + w : " wake " + (m & 0xff));
                Words(sb, " b2w", s.ToInt64() + 0x140, 7);
                Words(sb, " cm", s.ToInt64() + 0xb0, 7);
                sb.Append(" gpose");
                foreach (var x in PxShapes.Sret(s.ToInt64(), 0x98, 7)) sb.Append(' ').Append(x.ToString("x8"));
                _log(sb.ToString());
                orig(s, v, m, w);
            };
            Alive.Add(orig);
            return Stub(hook, out ret);
        }

        /// A native stub that keeps the caller's return address (`mov rax,[rsp]; mov [slot],rax; jmp hook`); `slot` is
        /// read by the hook. Not reentrant: one slot per stub.
        private static IntPtr Stub(Delegate hook, out IntPtr slot)
        {
            if (_page == IntPtr.Zero) _page = mmap(IntPtr.Zero, (UIntPtr)4096, 7, 0x22, -1, IntPtr.Zero);
            Alive.Add(hook);
            var at = _page + 64 * _stubs;
            slot = _page + 2048 + 8 * _stubs++;
            var code = new List<byte> { 0x48, 0x8b, 0x04, 0x24, 0x49, 0xbb };
            code.AddRange(BitConverter.GetBytes(slot.ToInt64()));
            code.AddRange(new byte[] { 0x49, 0x89, 0x03, 0x48, 0xb8 });
            code.AddRange(BitConverter.GetBytes(Marshal.GetFunctionPointerForDelegate(hook).ToInt64()));
            code.AddRange(new byte[] { 0xff, 0xe0 });
            Marshal.Copy(code.ToArray(), 0, at, code.Count);
            return at;
        }

        private static void Base(long fnSlot)
        {
            if (_base != 0) return;
            dladdr((IntPtr)PxIds.P(fnSlot), out var info);
            _base = info.Fbase.ToInt64();
        }

        /// A shape's +0x98 setLocalPose: `px setLocalPose <shape> ret <UnityPlayer offset> arg q p old q p`.
        private static void HookShape(long shape)
        {
            if (_shapeVt == IntPtr.Zero)
            {
                var vt = PxIds.P(shape);
                _setLocalOrig = Orig<SetLocalPoseFn>(vt, 0x98);
                Base(vt + 0x98);
                IntPtr ret = IntPtr.Zero;
                SetLocalPoseFn setLocal = (s, p) =>
                {
                    var sb = new StringBuilder(256).Append("px setLocalPose ").Append(s.ToInt64().ToString("x"));
                    sb.Append(" ret ").Append((Marshal.ReadInt64(ret) - _base).ToString("x"));
                    Words(sb, " arg", p.ToInt64(), 7);
                    sb.Append(" old");
                    foreach (var w in PxShapes.Sret(s.ToInt64(), 0xa0, 7)) sb.Append(' ').Append(w.ToString("x8"));
                    _log(sb.ToString());
                    _setLocalOrig(s, p);
                };
                var stub = Stub(setLocal, out ret);
                _shapeVt = Marshal.AllocHGlobal(VtBytes);
                var bytes = new byte[VtBytes];
                Marshal.Copy((IntPtr)vt, bytes, 0, VtBytes);
                Marshal.Copy(bytes, 0, _shapeVt, VtBytes);
                Marshal.WriteIntPtr(_shapeVt, 0x98, stub);
            }
            Marshal.WriteIntPtr((IntPtr)shape, _shapeVt);
        }

        private static T Orig<T>(long vt, int slot) where T : Delegate =>
            (T)Marshal.GetDelegateForFunctionPointer((IntPtr)PxIds.P(vt + slot), typeof(T));

        private static void Around(IntPtr self, string name, IntPtr arg, int words, string extra, Action call)
        {
            var a = self.ToInt64();
            var sb = new StringBuilder(256).Append("px ").Append(name).Append(' ').Append(a.ToString("x"))
                .Append(" nb ").Append(PxShapes.List(a).Length);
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
