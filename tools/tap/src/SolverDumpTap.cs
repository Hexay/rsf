using System;
using System.Globalization;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_SOLVER_DUMP=&lt;solverdump.so&gt; (with RSFDUMP_OUT, RSFDUMP_LIB=UnityPlayer.so, RSFDUMP_SOLVEV/SOLVEP):
    /// loads tools/unity-native/solverdump.c into the server, which dumps PhysX's solver input and output for the
    /// bodies near each modular car's centre of mass, set at its VehicleFixedUpdate (CarShapesTap history).
    /// </summary>
    internal static class SolverDumpTap
    {
        private delegate int InstallFn();
        private delegate void TargetFn([MarshalAs(UnmanagedType.LPStr)] string tag, float x, float y, float z);
        private delegate void MarkFn([MarshalAs(UnmanagedType.LPStr)] string mark);

        [DllImport("libdl.so.2")] private static extern IntPtr dlopen(string file, int mode);
        [DllImport("libdl.so.2")] private static extern IntPtr dlsym(IntPtr handle, string name);

        private static TargetFn _target;
        private static MarkFn _mark;

        internal static void Arm()
        {
            var lib = Environment.GetEnvironmentVariable("RSF_TAP_SOLVER_DUMP");
            if (string.IsNullOrEmpty(lib)) return;
            var h = dlopen(lib, 2);
            if (h == IntPtr.Zero) { Debug.LogWarning("[rsf-tap] solver dump: dlopen failed " + lib); return; }
            T Fn<T>(string name) => Marshal.GetDelegateForFunctionPointer<T>(dlsym(h, name));
            var slots = Fn<InstallFn>("rsfdump_install")();
            _target = Fn<TargetFn>("rsfdump_target");
            _mark = Fn<MarkFn>("rsfdump_mark");
            Debug.Log("[rsf-tap] solver dump: " + slots + " vtable slots");
        }

        internal static void Fixed(BaseEntity car, Rigidbody rb)
        {
            if (_target == null || rb == null) return;
            var id = (car.net?.ID.Value ?? 0).ToString(CultureInfo.InvariantCulture);
            _mark(id + " " + BitConverter.ToInt32(BitConverter.GetBytes(Time.fixedTime), 0).ToString("x8"));
            Target(id, rb);
        }

        /// Another body to dump under `tag` (a ram's door), matched at its centre of mass.
        internal static void Target(string tag, Rigidbody rb)
        {
            if (_target == null || rb == null) return;
            var c = rb.worldCenterOfMass;
            _target(tag, c.x, c.y, c.z);
        }
    }
}
