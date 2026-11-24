using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// unitymath_icalls.json: each Quaternion/Vector3/Transform/Mathf/AnimationCurve/Matrix4x4 and
    /// Rigidbody/WheelCollider/Collider/Physics internal call's address as an offset into UnityPlayer.so
    /// (stripped, and the icall names are not referenced from its code), for disassembling the native code.
    /// </summary>
    internal static class MathIcalls
    {
        [DllImport("libmonobdwgc-2.0.so")]
        private static extern IntPtr mono_lookup_internal_call(IntPtr method);

        private static readonly Type[] Types =
        {
            typeof(Quaternion), typeof(Vector3), typeof(Transform), typeof(Mathf), typeof(AnimationCurve), typeof(Matrix4x4),
            typeof(Rigidbody), typeof(WheelCollider), typeof(Collider), typeof(Physics),
        };

        public static void Dump(Out o)
        {
            var player = PlayerBase();
            var calls = Out.Obj();
            foreach (var t in Types)
            foreach (var m in t.GetMethods(BindingFlags.Static | BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
            {
                if ((m.MethodImplementationFlags & MethodImplAttributes.InternalCall) == 0) continue;
                var addr = (long)mono_lookup_internal_call(m.MethodHandle.Value);
                calls[t.Name + "::" + m.Name] = "0x" + (addr - player).ToString("x");
            }
            var tree = Out.Obj();
            tree["unityPlayerBase"] = "0x" + player.ToString("x");
            tree["icalls"] = calls;
            // RSF_TRUTH_PEEK=0x22ba0d8,…: the pointer each .bss slot holds once booted (a runtime-installed dispatch), as an offset.
            var peek = Out.Obj();
            foreach (var s in (Environment.GetEnvironmentVariable("RSF_TRUTH_PEEK") ?? "").Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries))
            {
                var slot = Convert.ToInt64(s, 16);
                peek[s] = "0x" + ((long)Marshal.ReadIntPtr(new IntPtr(player + slot)) - player).ToString("x");
            }
            tree["peek"] = peek;
            o.Write("unitymath_icalls.json", tree, calls.Count);
        }

        private static long PlayerBase()
        {
            foreach (var line in File.ReadAllLines("/proc/self/maps"))
                if (line.EndsWith("/UnityPlayer.so"))
                    return Convert.ToInt64(line.Substring(0, line.IndexOf('-')), 16);
            return 0;
        }
    }
}
