using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// unitymath_icalls.json: each Quaternion/Vector3/Transform/Mathf/AnimationCurve internal call's address as an
    /// offset into UnityPlayer.so (stripped, and the icall names are not referenced from its code),
    /// for disassembling the native math.
    /// </summary>
    internal static class MathIcalls
    {
        [DllImport("libmonobdwgc-2.0.so")]
        private static extern IntPtr mono_lookup_internal_call(IntPtr method);

        public static void Dump(Out o)
        {
            var player = PlayerBase();
            var calls = Out.Obj();
            foreach (var t in new[] { typeof(Quaternion), typeof(Vector3), typeof(Transform), typeof(Mathf), typeof(AnimationCurve), typeof(Matrix4x4) })
            foreach (var m in t.GetMethods(BindingFlags.Static | BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
            {
                if ((m.MethodImplementationFlags & MethodImplAttributes.InternalCall) == 0) continue;
                var addr = (long)mono_lookup_internal_call(m.MethodHandle.Value);
                calls[t.Name + "::" + m.Name] = "0x" + (addr - player).ToString("x");
            }
            var tree = Out.Obj();
            tree["unityPlayerBase"] = "0x" + player.ToString("x");
            tree["icalls"] = calls;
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
