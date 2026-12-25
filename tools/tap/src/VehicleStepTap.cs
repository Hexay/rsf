using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Rsf.Truth;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_VEHICLESTEPS=&lt;prefab short name&gt;: the first such BaseVehicle from its instantiation through RSF_TAP_VEHICLESTEPS_N
    /// (3) fixed steps, in call order, into vehiclesteps.txt (f32 as hex). `call`: a script call's start and end with the frame,
    /// the transform and the actor's 0x100 Sc::BodyCore bytes (BodyStepTap's `core`). `px`: Unity's writes to the actor and its shapes
    /// between them (CarPxHook; RSF_TAP_CAR_PX_VEL=1 adds velocities and forces). `shape`: PxShapes.Record words, in actor
    /// order; `hull`: a cooked convex mesh. `vsim`/`vdyn`: the PxVehicle (CarWheelTap). Unity's wheel getters run only after a step.
    /// </summary>
    internal static class VehicleStepTap
    {
        private const int Core = 0x80, CoreBytes = 0x100;
        private static StreamWriter _out;
        private static string _name;
        private static int _steps, _step;
        private static BaseVehicle _car;
        private static Rigidbody _rb;
        private static bool _stepped, _done;

        public static void Arm(Harmony harmony, string dir)
        {
            _name = Environment.GetEnvironmentVariable("RSF_TAP_VEHICLESTEPS");
            if (string.IsNullOrEmpty(_name)) return;
            _steps = int.Parse(Environment.GetEnvironmentVariable("RSF_TAP_VEHICLESTEPS_N") ?? "3", CultureInfo.InvariantCulture);
            _out = new StreamWriter(Path.Combine(dir, "vehiclesteps.txt")) { AutoFlush = true };
            var pre = new HarmonyMethod(typeof(VehicleStepTap), nameof(CallPrefix)) { priority = Priority.First };
            var post = new HarmonyMethod(typeof(VehicleStepTap), nameof(CallPostfix)) { priority = Priority.Last };
            foreach (var (type, method) in new[]
            {
                (typeof(BaseVehicle), nameof(BaseVehicle.ServerInit)), (typeof(MagnetCrane), nameof(MagnetCrane.ServerInit)),
                (typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)), (typeof(BaseVehicle), "VehicleFixedUpdate"),
                (typeof(MagnetCrane), nameof(MagnetCrane.VehicleFixedUpdate)), (typeof(MagnetCrane), nameof(MagnetCrane.UpdateAnimator)),
                (typeof(BaseEntity), "NetworkPositionTick"),
            })
            {
                var m = AccessTools.DeclaredMethod(type, method);
                if (m == null) { _out.WriteLine($"no method {type.Name}.{method}"); continue; }
                harmony.Patch(m, prefix: pre, postfix: post);
            }
            harmony.Patch(AccessTools.Method(typeof(GameManager), nameof(GameManager.CreateEntity)),
                prefix: new HarmonyMethod(typeof(VehicleStepTap), nameof(CreatePrefix)), postfix: new HarmonyMethod(typeof(VehicleStepTap), nameof(CreatePostfix)));
            harmony.Patch(AccessTools.Method(typeof(ServerMgr), "FixedUpdate"), prefix: new HarmonyMethod(typeof(VehicleStepTap), nameof(StepPrefix)));
            harmony.Patch(AccessTools.Method(typeof(ServerMgr), "Update"), prefix: new HarmonyMethod(typeof(VehicleStepTap), nameof(UpdatePrefix)));
            Debug.Log($"[rsf-tap] vehiclesteps: {_name}, {_steps} steps");
        }

        private static Action _unhook;

        /// Every actor's mass-frame calls while the vehicle's prefab is instantiated.
        private static void CreatePrefix(string strPrefab, Vector3 pos, Quaternion rot)
        {
            if (_car != null || _unhook != null || strPrefab == null || !strPrefab.EndsWith("/" + _name + ".prefab")) return;
            var any = UnityEngine.Object.FindObjectsByType<Rigidbody>(FindObjectsSortMode.None).Select(PxIds.Actor).FirstOrDefault(a => a != 0);
            if (any == 0) { _out.WriteLine("create: no actor to hook"); return; }
            _out.WriteLine($"create start p{V(pos)} q{Q(rot)}");
            _unhook = CarPxHook.HookClass(any, Created);
        }

        /// A `px` line of the instantiation; each mass round's start also names the shape that joined last.
        private static void Created(string line)
        {
            _out.WriteLine("  " + line);
            var w = line.Split(' ');
            if (w[1] != "setMass" || w[3] == "done") return;
            var s = PxShapes.List(Convert.ToInt64(w[3], 16)).LastOrDefault();
            if (s != 0) _out.WriteLine("  last" + F(PxShapes.Record(s).Take(17).ToArray()));
        }

        /// Its colliders join only when the caller activates it (SpawnGroup.Spawn's AwakeFromInstantiate), so `Attach` unhooks.
        private static void CreatePostfix()
        {
            if (_unhook != null && _car == null) _out.WriteLine("create end");
        }

        private static void CallPrefix(BaseNetworkable __instance, System.Reflection.MethodBase __originalMethod) => Call(__instance, __originalMethod, "start");

        private static void CallPostfix(BaseNetworkable __instance, System.Reflection.MethodBase __originalMethod) => Call(__instance, __originalMethod, "end");

        private static void Call(BaseNetworkable e, System.Reflection.MethodBase m, string at)
        {
            if (_done || e == null || (_car != null ? !ReferenceEquals(e, _car) : !(e is BaseVehicle) || e.ShortPrefabName != _name)) return;
            if (_car == null) Attach((BaseVehicle)e);
            Line($"call {m.DeclaringType?.Name}.{m.Name} {at}");
        }

        private static void Attach(BaseVehicle car)
        {
            _car = car;
            _unhook?.Invoke();
            _unhook = null;
            _rb = car.GetComponent<Rigidbody>();
            Line("attach");
            Shapes();
            var actor = PxIds.Actor(_rb);
            if (actor != 0) CarPxHook.Hook(actor, s => _out.WriteLine("  " + s));
        }

        /// The first patch of a fixed step: before the scripts.
        private static void StepPrefix()
        {
            if (_car == null || _done) return;
            _step++;
            _stepped = true;
            Line($"step {_step} scripts");
        }

        /// After PhysX's step and before the frame's invokes.
        private static void UpdatePrefix()
        {
            if (!_stepped || _done) return;
            _stepped = false;
            Line($"step {_step} simulated");
            Shapes();
            CarWheelTap.Memory(_out, _car, _rb);
            CarWheelTap.Write(_out, _car, _rb, false);
            if (_step < _steps) return;
            _done = true;
            CarWheelTap.Write(_out, _car, _rb, true);
            foreach (var j in _car.GetComponentsInChildren<Joint>(true)) JointLine(j);
            Near();
            _out.WriteLine("done");
        }

        private static void Line(string what)
        {
            var t = _car.transform;
            var actor = PxIds.Actor(_rb);
            var core = actor == 0 ? null : PxIds.Bytes(actor + Core, CoreBytes);
            var sb = new StringBuilder(1024).Append(what).Append(" f ").Append(DetClock.FrameCount()).Append(" t").Append(F(Time.fixedTime))
                .Append(" p").Append(V(t.position)).Append(" q").Append(Q(t.rotation)).Append(" actor ").Append(actor.ToString("x")).Append(" core");
            for (int i = 0; core != null && i < CoreBytes; i += 4) sb.Append(' ').Append(BitConverter.ToUInt32(core, i).ToString("x8"));
            _out.WriteLine(sb.ToString());
        }

        private static readonly HashSet<long> Hulls = new HashSet<long>();

        private static void Shapes()
        {
            var actor = PxIds.Actor(_rb);
            if (actor == 0) return;
            var cols = new Dictionary<long, Collider>();
            foreach (var c in _car.GetComponentsInChildren<Collider>(true)) cols[PxIds.Native(c)] = c;
            foreach (var s in PxShapes.List(actor))
            {
                cols.TryGetValue(PxIds.P(s + 16), out var c);
                _out.WriteLine($"  shape {(c == null ? "-" : $"{c.GetType().Name}:{c.name}:{c.gameObject.layer}")}{F(PxShapes.Record(s))}");
                var mesh = PxShapes.ConvexMesh(PxShapes.Sret(s, 0x50, PxShapes.GeomWords));
                if (mesh != 0 && Hulls.Add(mesh)) Hull(mesh, c is MeshCollider mc && mc.sharedMesh != null ? mc.sharedMesh.name : "-");
            }
        }

        /// Gu::ConvexHullData at mesh +0x20 (tools/truth ConvexHullDump.Hull), its polygons and vertices.
        private static void Hull(long mesh, string name)
        {
            var word = (uint)PxIds.U(mesh + 0x44);
            int nv = (int)(word >> 16 & 0xff), np = (int)(word >> 24 & 0xff);
            _out.WriteLine($"  hull {name} head{Words(mesh + 0x20, 18)} polys{Words(PxIds.P(mesh + 0x48), 5 * np)} verts{Words(PxShapes.HullVertices(mesh), 3 * nv)}");
        }

        private static void JointLine(Joint j)
        {
            var other = j.connectedBody;
            var own = j.GetComponent<Rigidbody>();
            _out.WriteLine($"joint {j.GetType().Name} on {j.name} kinematic {own != null && own.isKinematic} connected {(other == null ? "-" : other.name)}"
                + $" anchor{V(j.anchor)} axis{V(j.axis)} connectedAnchor{V(j.connectedAnchor)} auto {j.autoConfigureConnectedAnchor}"
                + $" break{F(j.breakForce, j.breakTorque)} collision {j.enableCollision} preprocessing {j.enablePreprocessing} scale{F(j.massScale, j.connectedMassScale)}");
        }

        /// Every collider of another body whose bounds touch the vehicle's.
        private static void Near()
        {
            var own = _car.GetComponentsInChildren<Collider>(true);
            var box = own[0].bounds;
            foreach (var c in own.Where(c => c.enabled && c.gameObject.activeInHierarchy)) box.Encapsulate(c.bounds);
            foreach (var c in Physics.OverlapBox(box.center, box.extents, Quaternion.identity, -1, QueryTriggerInteraction.Collide).Except(own))
                _out.WriteLine($"near {c.GetType().Name} {c.name} layer {c.gameObject.layer} trigger {c.isTrigger} body {(c.attachedRigidbody == null ? "-" : c.attachedRigidbody.name)}"
                    + $" p{V(c.transform.position)} q{Q(c.transform.rotation)} bounds{V(c.bounds.center)}{V(c.bounds.extents)}");
        }

        private static string Words(long at, int n) => string.Concat(Enumerable.Range(0, n).Select(i => " " + ((uint)PxIds.U(at + 4 * i)).ToString("x8")));
        private static string V(Vector3 v) => F(v.x, v.y, v.z);
        private static string Q(Quaternion q) => F(q.x, q.y, q.z, q.w);
        private static string F(params float[] f) => string.Concat(f.Select(x => " " + ((uint)BitConverter.SingleToInt32Bits(x)).ToString("x8")));
    }
}
