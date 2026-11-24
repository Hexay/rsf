using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_CAR_SHAPES=1: at each `ModularCar.ModuleHurt`, the car Rigidbody's PhysX shape list into
    /// carshapes.txt, read through the actor's own vtable as UnityPlayer.so's ClosestPointOnBounds does
    /// (dispatch slot 0x28, build 26139947: +0xb8 getNbShapes, +0xc0 getShapes, +0x98 getGlobalPose, +0xe0
    /// getCMassLocalPose; shape +0xa0 getLocalPose, +0x50 getGeometry). Per shape: the Collider whose native
    /// object is its userData, the local pose (PxTransform q, p) and the PxGeometryHolder words, f32 hex.
    /// A car's list prints again only when it changes. Around each `BaseVehicle.DoExplosionForce` on a car, a
    /// `dxf pre|post` line: the actor's vtable (UnityPlayer.so-relative) and what the GetAccumulatedForce/Torque
    /// handlers (slots 0x24/0x25) read: vfuncs +0x1f8, +0x1f0, +0x208, +0x200 (vec3) and +0x210 (3×3); `rc pre|post
    /// <module> <car>` the same around `BaseVehicleModule.RefreshConditionals`. Each such line ends in the raw
    /// body2World, inverses and body2Actor words (Raw). The first hurt also swaps the actor's vtable (CarPxHook) to
    /// log Unity's mass-frame setter calls. See research/vehicles/car-sim.md.
    /// </summary>
    internal static class CarShapesTap
    {
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate uint NbShapesFn(IntPtr self);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate uint GetShapesFn(IntPtr self, IntPtr buf, uint size, uint start);
        [UnmanagedFunctionPointer(CallingConvention.Cdecl)] private delegate IntPtr SretFn(IntPtr ret, IntPtr self);

        private const int GeomWords = 12;
        private static StreamWriter _out;
        private static IntPtr _buf;
        private static readonly Dictionary<ulong, string> Last = new Dictionary<ulong, string>();

        public static void Arm(Harmony harmony, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_CAR_SHAPES") != "1") return;
            _out = new StreamWriter(Path.Combine(dir, "carshapes.txt")) { AutoFlush = true };
            _buf = Marshal.AllocHGlobal(512);
            harmony.Patch(AccessTools.Method(typeof(ModularCar), nameof(ModularCar.ModuleHurt)),
                prefix: new HarmonyMethod(typeof(CarShapesTap), nameof(HurtPrefix)));
            harmony.Patch(AccessTools.Method(typeof(BaseVehicle), nameof(BaseVehicle.DoExplosionForce)),
                prefix: new HarmonyMethod(typeof(CarShapesTap), nameof(ForcePrefix)),
                postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(ForcePostfix)));
            harmony.Patch(AccessTools.Method(typeof(BaseVehicleModule), nameof(BaseVehicleModule.RefreshConditionals)),
                prefix: new HarmonyMethod(typeof(CarShapesTap), nameof(RefreshPrefix)),
                postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(RefreshPostfix)));
            Debug.Log("[rsf-tap] car shapes: ModularCar.ModuleHurt, BaseVehicle.DoExplosionForce, BaseVehicleModule.RefreshConditionals patched");
        }

        private static void ForcePrefix(BaseVehicle __instance) => Accumulators(__instance, "dxf pre");

        private static void ForcePostfix(BaseVehicle __instance) => Accumulators(__instance, "dxf post");

        private static void RefreshPrefix(BaseVehicleModule __instance) => Accumulators(__instance.Vehicle, "rc pre " + (__instance.net?.ID.Value ?? 0));

        private static void RefreshPostfix(BaseVehicleModule __instance) => Accumulators(__instance.Vehicle, "rc post " + (__instance.net?.ID.Value ?? 0));

        /// ` b2w <q p> inv <invI invMass> cm <q p>`: Sc::BodyCore's body2World (core+0xc0) and inverses (core+0x80), and
        /// the actor's stored body2Actor (+0xb0, getCMassLocalPose's unbuffered source), raw.
        private static void Raw(StringBuilder sb, long actor)
        {
            Words(sb, " b2w", actor + 0x140, 7);
            Words(sb, " inv", actor + 0x100, 4);
            Words(sb, " cm", actor + 0xb0, 7);
        }

        private static void Words(StringBuilder sb, string tag, long at, int n)
        {
            sb.Append(tag);
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)PxIds.U(at + 4 * i)).ToString("x8"));
        }

        private static long _base;

        private static long PlayerBase()
        {
            if (_base != 0) return _base;
            foreach (var l in File.ReadLines("/proc/self/maps"))
                if (l.EndsWith("UnityPlayer.so")) { _base = Convert.ToInt64(l.Substring(0, l.IndexOf('-')), 16); break; }
            return _base;
        }

        private static void Accumulators(BaseVehicle v, string side)
        {
            try
            {
                if (!(v is ModularCar)) return;
                var rb = v.GetComponent<Rigidbody>();
                var actor = rb == null ? 0 : PxIds.Actor(rb);
                if (actor == 0) return;
                var sb = new StringBuilder(512).Append(side).Append(' ')
                    .Append((v.net?.ID.Value ?? 0).ToString(CultureInfo.InvariantCulture))
                    .Append(" vt ").Append((PxIds.P(actor) - PlayerBase()).ToString("x"));
                foreach (var (name, slot, words) in new[] { ("acc", 0x1f8, 3), ("dv", 0x1f0, 3), ("aacc", 0x208, 3), ("adv", 0x200, 3), ("iw", 0x210, 9) })
                {
                    sb.Append(' ').Append(name);
                    Sret(sb, actor, slot, words);
                }
                Raw(sb, actor);
                _out.WriteLine(sb.ToString());
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] car shapes: " + ex); }
        }

        private static void HurtPrefix(ModularCar __instance)
        {
            try
            {
                var rb = __instance.GetComponent<Rigidbody>();
                var actor = rb == null ? 0 : PxIds.Actor(rb);
                if (actor != 0) CarPxHook.Hook(actor, _out.WriteLine);
                Dump(__instance);
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] car shapes: " + ex); }
        }

        private static T Fn<T>(long obj, int slot) where T : Delegate =>
            (T)Marshal.GetDelegateForFunctionPointer((IntPtr)PxIds.P(PxIds.P(obj) + slot), typeof(T));

        private static void Words(StringBuilder sb, IntPtr at, int n)
        {
            for (int i = 0; i < n; i++) sb.Append(' ').Append(((uint)Marshal.ReadInt32(at, 4 * i)).ToString("x8"));
        }

        private static void Sret(StringBuilder sb, long obj, int slot, int words)
        {
            Fn<SretFn>(obj, slot)(_buf, (IntPtr)obj);
            Words(sb, _buf, words);
        }

        private static string B(float f) => ((uint)BitConverter.SingleToInt32Bits(f)).ToString("x8");

        private static string RelPath(Transform t, Transform root)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.name.Replace(' ', '_'));
            parts.Reverse();
            return parts.Count == 0 ? "." : string.Join("/", parts);
        }

        private static void Dump(ModularCar car)
        {
            var rb = car.GetComponent<Rigidbody>();
            var actor = rb == null ? 0 : PxIds.Actor(rb);
            var id = car.net?.ID.Value ?? 0;
            var head = new StringBuilder(256).Append("hurt ").Append(id.ToString(CultureInfo.InvariantCulture))
                .Append(" frame ").Append(Time.frameCount);
            if (actor == 0) { _out.WriteLine(head.Append(" actor -")); return; }
            var cols = new Dictionary<long, Collider>();
            foreach (var c in car.GetComponentsInChildren<Collider>(true)) cols[PxIds.Native(c)] = c;
            var nb = Fn<NbShapesFn>(actor, 0xb8)((IntPtr)actor);
            var body = new StringBuilder(4096);
            var shapes = new long[nb];
            for (uint start = 0; start < nb;)
            {
                var got = Fn<GetShapesFn>(actor, 0xc0)((IntPtr)actor, _buf, 8, start);
                if (got == 0) break;
                for (int i = 0; i < got; i++) shapes[start + i] = Marshal.ReadInt64(_buf, 8 * i);
                start += got;
            }
            for (int i = 0; i < nb; i++)
            {
                var s = shapes[i];
                body.Append("  s ").Append(i).Append(' ').Append(s.ToString("x"));
                if (cols.TryGetValue(PxIds.P(s + 16), out var c))
                    body.Append(" col ").Append(c.GetType().Name).Append(' ').Append(RelPath(c.transform, car.transform))
                        .Append(" trig ").Append(c.isTrigger ? 1 : 0).Append(" en ").Append(c.enabled ? 1 : 0)
                        .Append(" layer ").Append(c.gameObject.layer).Append(" rb ").Append(c.attachedRigidbody == rb ? 1 : 0);
                else body.Append(" col ? ").Append(PxIds.P(s + 16).ToString("x"));
                body.Append(" pose");
                Sret(body, s, 0xa0, 7);
                body.Append(" geom");
                Fn<SretFn>(s, 0x50)(_buf, (IntPtr)s);
                Words(body, _buf, GeomWords);
                if (Marshal.ReadInt32(_buf) == 4) body.Append(" nv ").Append(PxIds.U(Marshal.ReadInt64(_buf, 0x20) + 0x46) & 0xff);
                body.Append('\n');
            }
            head.Append(" nb ").Append(nb).Append(" mass ").Append(B(rb.mass)).Append(" com ").Append(B(rb.centerOfMass.x)).Append(' ')
                .Append(B(rb.centerOfMass.y)).Append(' ').Append(B(rb.centerOfMass.z)).Append(" it ").Append(B(rb.inertiaTensor.x))
                .Append(' ').Append(B(rb.inertiaTensor.y)).Append(' ').Append(B(rb.inertiaTensor.z)).Append(" gpose");
            Sret(head, actor, 0x98, 7);
            head.Append(" cmass");
            Sret(head, actor, 0xe0, 7);
            var text = body.ToString();
            var same = Last.TryGetValue(id, out var prev) && prev == text;
            Last[id] = text;
            _out.WriteLine(head.Append(same ? " same" : "").ToString());
            if (!same) _out.Write(text);
        }
    }
}
