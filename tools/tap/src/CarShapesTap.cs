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
        private static StreamWriter _out;
        private static readonly Dictionary<ulong, string> Last = new Dictionary<ulong, string>();

        public static void Arm(Harmony harmony, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_CAR_SHAPES") != "1") return;
            _out = new StreamWriter(Path.Combine(dir, "carshapes.txt")) { AutoFlush = true };
            harmony.Patch(AccessTools.Method(typeof(ModularCar), nameof(ModularCar.ModuleHurt)),
                prefix: new HarmonyMethod(typeof(CarShapesTap), nameof(HurtPrefix)));
            harmony.Patch(AccessTools.Method(typeof(BaseVehicle), nameof(BaseVehicle.DoExplosionForce)),
                prefix: new HarmonyMethod(typeof(CarShapesTap), nameof(ForcePrefix)),
                postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(ForcePostfix)));
            harmony.Patch(AccessTools.Method(typeof(BaseVehicleModule), nameof(BaseVehicleModule.RefreshConditionals)),
                prefix: new HarmonyMethod(typeof(CarShapesTap), nameof(RefreshPrefix)),
                postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(RefreshPostfix)));
            if (Environment.GetEnvironmentVariable("RSF_TAP_CAR_SHAPES_HISTORY") == "1")
            {
                harmony.Patch(AccessTools.Method(typeof(BaseModularVehicle), nameof(BaseModularVehicle.ServerInit)),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(InitPostfix)));
                harmony.Patch(AccessTools.Method(typeof(BaseEntity), nameof(BaseEntity.SetParent), new[] { typeof(BaseEntity), typeof(uint), typeof(bool), typeof(bool) }),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(ParentPostfix)));
                harmony.Patch(AccessTools.Method(typeof(BaseModularVehicle), "ModuleEntityAdded"),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(AddedPostfix)));
                harmony.Patch(AccessTools.Method(typeof(BaseModularVehicle), "ModuleEntityRemoved"),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(RemovedPostfix)));
                harmony.Patch(AccessTools.Method(typeof(BaseModularVehicle), nameof(BaseModularVehicle.PostServerLoad)),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(LoadPostfix)));
                harmony.Patch(AccessTools.Method(typeof(ModularCar), "VehicleFixedUpdate"),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(FixedPostfix)));
                harmony.Patch(AccessTools.Method(typeof(BatteringRam), nameof(BatteringRam.ServerInit)),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(RamInitPostfix)));
                harmony.Patch(AccessTools.Method(typeof(BatteringRam), nameof(BatteringRam.VehicleFixedUpdate)),
                    postfix: new HarmonyMethod(typeof(CarShapesTap), nameof(RamFixedPostfix)));
            }
            Debug.Log("[rsf-tap] car shapes: ModularCar.ModuleHurt, BaseVehicle.DoExplosionForce, BaseVehicleModule.RefreshConditionals patched");
        }

        /// RSF_TAP_CAR_SHAPES_HISTORY=1: the shape list (printed when changed) after each step that can attach or detach a
        /// car's shapes: ServerInit, a SetParent onto a car, ModuleEntityAdded/Removed, PostServerLoad, each refresh, each ModularCar.VehicleFixedUpdate (hurt-trigger toggles).
        private static void History(BaseEntity car, string tag)
        {
            try
            {
                if (car is ModularCar mc) Dump(mc, tag);
                Cids(car?.GetComponent<Rigidbody>(), tag + " " + Id(car));
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] car shapes: " + ex); }
        }

        private static string _lastCids;

        /// RSF_TAP_CONSTRAINT_IDS=1: `cids <event> frame <n> pool … cons …` (PxIds.Constraints) whenever the scene's
        /// constraint IDs changed since the last line: the ids that order the solve (wheelcollider.md § Solve order).
        private static void Cids(Rigidbody rb, string tag)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_CONSTRAINT_IDS") != "1" || rb == null) return;
            var s = PxIds.Constraints(PxIds.SceneOf(rb));
            if (s == "" || s == _lastCids) return;
            _lastCids = s;
            _out.WriteLine("cids " + tag + " frame " + Time.frameCount.ToString(CultureInfo.InvariantCulture) + " " + s);
        }

        private static string Id(BaseEntity e) => (e?.net?.ID.Value ?? 0).ToString(CultureInfo.InvariantCulture) + " " + (e == null ? "-" : e.ShortPrefabName);

        private static void InitPostfix(BaseModularVehicle __instance)
        {
            // RSF_TAP_CAR_PX_INIT=1: the px calls (mass rounds) from creation on, not from the first hurt
            if (Environment.GetEnvironmentVariable("RSF_TAP_CAR_PX_INIT") == "1" && __instance is ModularCar)
            {
                var rb = __instance.GetComponent<Rigidbody>();
                var actor = rb == null ? 0 : PxIds.Actor(rb);
                if (actor != 0) CarPxHook.Hook(actor, _out.WriteLine);
            }
            History(__instance, "init");
        }

        private static void FixedPostfix(ModularCar __instance)
        {
            History(__instance, "fixed");
            SolverDumpTap.Fixed(__instance, __instance.GetComponent<Rigidbody>());
        }

        private static void RamInitPostfix(BatteringRam __instance)
        {
            try
            {
                if (Environment.GetEnvironmentVariable("RSF_TAP_CAR_PX_INIT") == "1")
                    foreach (var rb in new[] { __instance.GetComponent<Rigidbody>(), Door(__instance) })
                    {
                        var actor = rb == null ? 0 : PxIds.Actor(rb);
                        if (actor != 0) CarPxHook.Hook(actor, _out.WriteLine);
                    }
                DumpRam(__instance, "init");
                Cids(__instance.GetComponent<Rigidbody>(), "init " + Id(__instance));
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] car shapes: " + ex); }
        }

        private static void RamFixedPostfix(BatteringRam __instance)
        {
            try
            {
                DumpRam(__instance, "fixed");
                Cids(__instance.GetComponent<Rigidbody>(), "fixed " + Id(__instance));
                if (CarWheelTap.On) RamJointTap.Write(_out, PlayerBase());
                SolverDumpTap.Fixed(__instance, __instance.GetComponent<Rigidbody>());
                var door = Door(__instance);
                if (door != null) SolverDumpTap.Target(((__instance.net?.ID.Value ?? 0) + DoorId).ToString(CultureInfo.InvariantCulture), door);
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] car shapes: " + ex); }
        }

        private static void LoadPostfix(BaseModularVehicle __instance) => History(__instance, "load");

        private static void ParentPostfix(BaseEntity __instance, BaseEntity entity) => History(entity, "parent " + Id(__instance));

        private static void AddedPostfix(BaseModularVehicle __instance, BaseVehicleModule addedModule) => History(__instance, "added " + Id(addedModule));

        private static void RemovedPostfix(BaseModularVehicle __instance, BaseVehicleModule removedModule) => History(__instance, "removed " + Id(removedModule));

        private static void ForcePrefix(BaseVehicle __instance) => Accumulators(__instance, "dxf pre");

        private static void ForcePostfix(BaseVehicle __instance) => Accumulators(__instance, "dxf post");

        private static void RefreshPrefix(BaseVehicleModule __instance) => Accumulators(__instance.Vehicle, "rc pre " + (__instance.net?.ID.Value ?? 0));

        private static void RefreshPostfix(BaseVehicleModule __instance)
        {
            Accumulators(__instance.Vehicle, "rc post " + (__instance.net?.ID.Value ?? 0));
            if (Environment.GetEnvironmentVariable("RSF_TAP_CAR_SHAPES_HISTORY") == "1") History(__instance.Vehicle, "refresh " + Id(__instance));
        }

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
                Dump(__instance, "hurt");
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] car shapes: " + ex); }
        }

        private static void Hex(StringBuilder sb, uint[] words)
        {
            foreach (var w in words) sb.Append(' ').Append(w.ToString("x8"));
        }

        private static void Sret(StringBuilder sb, long obj, int slot, int words) => Hex(sb, PxShapes.Sret(obj, slot, words));

        private static string B(float f) => ((uint)BitConverter.SingleToInt32Bits(f)).ToString("x8");

        private static string RelPath(Transform t, Transform root)
        {
            var parts = new List<string>();
            for (; t != null && t != root; t = t.parent) parts.Add(t.name.Replace(' ', '_'));
            parts.Reverse();
            return parts.Count == 0 ? "." : string.Join("/", parts);
        }

        private static void V(StringBuilder sb, Vector3 v) => sb.Append(' ').Append(B(v.x)).Append(' ').Append(B(v.y)).Append(' ').Append(B(v.z));

        private static void Q(StringBuilder sb, Quaternion q) =>
            sb.Append(' ').Append(B(q.x)).Append(' ').Append(B(q.y)).Append(' ').Append(B(q.z)).Append(' ').Append(B(q.w));

        private static void Dump(ModularCar car, string tag) => Dump(car, car.GetComponent<Rigidbody>(), car.net?.ID.Value ?? 0, tag);

        /// A BatteringRam's door is its own Rigidbody (shapes, 2 wheels), dumped as `<net id + DoorId>`.
        private const ulong DoorId = 1000000000000;

        private static readonly System.Reflection.FieldInfo RamDoor = AccessTools.Field(typeof(BatteringRam), "doorRigidBody");

        private static Rigidbody Door(BatteringRam ram) => RamDoor?.GetValue(ram) as Rigidbody;

        private static void DumpRam(BatteringRam ram, string tag)
        {
            var id = ram.net?.ID.Value ?? 0;
            Dump(ram, ram.GetComponent<Rigidbody>(), id, tag);
            var door = Door(ram);
            if (door != null) Dump(door, door, id + DoorId, tag);
        }

        /// `car`'s transform roots the body; only `rb`'s shapes and wheels are listed.
        private static void Dump(Component car, Rigidbody rb, ulong id, string tag)
        {
            var actor = rb == null ? 0 : PxIds.Actor(rb);
            var head = new StringBuilder(256).Append(tag).Append(' ').Append(id.ToString(CultureInfo.InvariantCulture))
                .Append(" frame ").Append(Time.frameCount).Append(" prefab ").Append(car is BaseEntity be ? be.PrefabName : car.name);
            if (actor == 0) { _out.WriteLine(head.Append(" actor -")); return; }
            var cols = new Dictionary<long, Collider>();
            var order = new Dictionary<long, int>();
            foreach (var c in car.GetComponentsInChildren<Collider>(true))
            {
                order[PxIds.Native(c)] = order.Count;
                cols[PxIds.Native(c)] = c;
            }
            var shapes = PxShapes.List(actor);
            var nb = shapes.Length;
            var body = new StringBuilder(4096);
            for (int i = 0; i < nb; i++)
            {
                var s = shapes[i];
                body.Append("  s ").Append(i).Append(' ').Append(s.ToString("x"));
                if (cols.TryGetValue(PxIds.P(s + 16), out var c))
                    body.Append(" col ").Append(c.GetType().Name).Append(' ').Append(RelPath(c.transform, car.transform))
                        .Append(" trig ").Append(c.isTrigger ? 1 : 0).Append(" en ").Append(c.enabled ? 1 : 0)
                        .Append(" layer ").Append(c.gameObject.layer).Append(" rb ").Append(c.attachedRigidbody == rb ? 1 : 0)
                        .Append(" gc ").Append(order[PxIds.P(s + 16)]);
                else body.Append(" col ? ").Append(PxIds.P(s + 16).ToString("x"));
                if (c != null)
                {
                    var owner = c.GetComponentInParent<BaseEntity>();
                    var ot = owner != null ? owner.transform : c.transform;
                    body.Append(" owner ").Append(owner != null ? owner.PrefabName : "-").Append(' ')
                        .Append((owner?.net?.ID.Value ?? 0).ToString(CultureInfo.InvariantCulture));
                    // the collider's index among its owner's own colliders: truth carbodies.json's order
                    var mine = owner == null ? new Collider[0] : System.Array.FindAll(owner.GetComponentsInChildren<Collider>(true),
                        x => x.GetComponentInParent<BaseEntity>() == owner);
                    body.Append(" oi ").Append(System.Array.IndexOf(mine, c));
                    body.Append(" lossy");
                    V(body, c.transform.lossyScale);
                    body.Append(" olocal");
                    V(body, ot.localPosition);
                    Q(body, ot.localRotation);
                    // every transform from below the car down to the owner, root first: a nested owner's frame
                    var up = new List<Transform>();
                    for (var x = ot; x != null && x != car.transform; x = x.parent) up.Add(x);
                    up.Reverse();
                    body.Append(" ochain ").Append(up.Count);
                    foreach (var x in up)
                    {
                        V(body, x.localPosition);
                        Q(body, x.localRotation);
                    }
                }
                body.Append(" pose");
                Sret(body, s, 0xa0, 7);
                body.Append(" geom");
                var geom = PxShapes.Sret(s, 0x50, PxShapes.GeomWords);
                Hex(body, geom);
                if (geom[0] == 4) body.Append(" nv ").Append(PxIds.U(PxShapes.ConvexMesh(geom) + 0x46) & 0xff);
                body.Append('\n');
            }
            head.Append(" nb ").Append(nb).Append(" mass ").Append(B(rb.mass)).Append(" com ").Append(B(rb.centerOfMass.x)).Append(' ')
                .Append(B(rb.centerOfMass.y)).Append(' ').Append(B(rb.centerOfMass.z)).Append(" it ").Append(B(rb.inertiaTensor.x))
                .Append(' ').Append(B(rb.inertiaTensor.y)).Append(' ').Append(B(rb.inertiaTensor.z)).Append(" tf");
            V(head, car.transform.position);
            Q(head, car.transform.rotation);
            head.Append(" actor ").Append(actor.ToString("x")).Append(" gpose");
            Sret(head, actor, 0x98, 7);
            head.Append(" cmass");
            Sret(head, actor, 0xe0, 7);
            head.Append(" lv");
            V(head, rb.velocity);
            head.Append(" av");
            V(head, rb.angularVelocity);
            head.Append(" damp ").Append(B(rb.drag)).Append(' ').Append(B(rb.angularDrag)).Append(" sleep ").Append(rb.IsSleeping() ? 1 : 0)
                .Append(" fdt ").Append(B(Time.fixedDeltaTime)).Append(" t ").Append(B(Time.fixedTime));
            var text = body.ToString();
            var same = Last.TryGetValue(id, out var prev) && prev == text;
            Last[id] = text;
            _out.WriteLine(head.Append(same ? " same" : "").ToString());
            if (!same) _out.Write(text);
            if (CarWheelTap.On && (tag == "init" || tag == "fixed")) CarWheelTap.Write(_out, car, rb, tag == "init");
            if (CarWheelTap.On && tag == "fixed") CarWheelTap.Memory(_out, car, rb);
        }
    }
}
