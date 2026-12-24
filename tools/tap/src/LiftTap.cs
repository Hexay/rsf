using System;
using System.IO;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_LIFT=1: the modular car lift's motion into lift.txt (docs/server/VEHICLES.md § Car lift), f32 hex. Per
    /// `ModularCarGarage.FixedUpdate` a `pre` and a `post` line (animation state, joints, the snap point, the
    /// occupant car's body), per car `VehicleFixedUpdate` a `car` line, per occupant trigger enter/leave and
    /// MoveLiftUp/Down a line, in call order. `rsf.dumplift <tag>`: the prefab's clip facts and the clip
    /// sampled over its length (moves that lift: use an empty one).
    /// </summary>
    internal static class LiftTap
    {
        private static StreamWriter _out;
        private static readonly AccessTools.FieldRef<ModularCarGarage, Animation> Anim = AccessTools.FieldRefAccess<ModularCarGarage, Animation>("vehicleLiftAnim");
        private static readonly AccessTools.FieldRef<ModularCarGarage, Transform> Lift = AccessTools.FieldRefAccess<ModularCarGarage, Transform>("vehicleLift");
        private static readonly AccessTools.FieldRef<ModularCarGarage, Transform> Snap = AccessTools.FieldRefAccess<ModularCarGarage, Transform>("vehicleLiftPos");
        private static readonly AccessTools.FieldRef<ModularCarGarage, ModularCar> Locked = AccessTools.FieldRefAccess<ModularCarGarage, ModularCar>("lockedOccupant");
        private static readonly AccessTools.FieldRef<ModularCarGarage, VehicleLiftOccupantTrigger> Trigger = AccessTools.FieldRefAccess<ModularCarGarage, VehicleLiftOccupantTrigger>("occupantTrigger");
        private static readonly AccessTools.FieldRef<ModularCarGarage, string> AnimName = AccessTools.FieldRefAccess<ModularCarGarage, string>("animName");

        public static void Arm(Harmony h, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_LIFT") != "1") return;
            _out = new StreamWriter(Path.Combine(dir, "lift.txt")) { AutoFlush = true };
            HarmonyMethod Own(string name) => new HarmonyMethod(typeof(LiftTap), name);
            h.Patch(AccessTools.Method(typeof(ModularCarGarage), "FixedUpdate"), prefix: Own(nameof(FixedPre)), postfix: Own(nameof(FixedPost)));
            h.Patch(AccessTools.Method(typeof(ModularCarGarage), "MoveLiftUp"), postfix: Own(nameof(Moved)));
            h.Patch(AccessTools.Method(typeof(ModularCarGarage), "MoveLiftDown"), postfix: Own(nameof(Moved)));
            h.Patch(AccessTools.Method(typeof(BaseModularVehicle), nameof(BaseModularVehicle.VehicleFixedUpdate)), prefix: Own(nameof(Car)));
            h.Patch(AccessTools.Method(typeof(ServerMgr), "Update"), postfix: Own(nameof(Frame)));
            h.Patch(AccessTools.Method(typeof(ServerMgr), "LateUpdate"), prefix: Own(nameof(Late)));
            h.Patch(AccessTools.Method(typeof(VehicleLiftOccupantTrigger), "OnEntityEnter"), postfix: Own(nameof(Touched)));
            h.Patch(AccessTools.Method(typeof(VehicleLiftOccupantTrigger), "OnEntityLeave"), postfix: Own(nameof(Touched)));
        }

        private static void Line(string s) =>
            _out?.WriteLine($"f{Time.frameCount - DetClock.StartFrame} {H(Time.fixedTime)} {s}");

        private static string H(float f) => BitConverter.ToUInt32(BitConverter.GetBytes(f), 0).ToString("x8");
        private static string H(Vector3 v) => $"{H(v.x)},{H(v.y)},{H(v.z)}";
        private static string H(Quaternion q) => $"{H(q.x)},{H(q.y)},{H(q.z)},{H(q.w)}";
        private static string World(Transform t) => $"{H(t.position)};{H(t.rotation)}";
        private static string Id(BaseNetworkable e) => e == null || e.net == null ? "-" : e.net.ID.Value.ToString();

        private static string State(AnimationState s) =>
            $"t={H(s.time)} sp={H(s.speed)} en={s.enabled} w={H(s.weight)}";

        /// The joints above and at `vehicleLift`, root first: each one's local rotation.
        private static string Joints(ModularCarGarage g)
        {
            var s = "";
            for (var t = Lift(g); t != null && t != g.transform; t = t.parent) s = $" {t.name}={H(t.localRotation)}{s}";
            return s;
        }

        private static string CarState(ModularCar c) => c == null ? "car=-"
            : $"car={Id(c)} at={World(c.transform)} kin={c.rigidBody.isKinematic} slp={c.rigidBody.IsSleeping()} v={H(c.rigidBody.velocity)} speed={H(c.GetSpeed())}";

        private static string Full(ModularCarGarage g)
        {
            var a = Anim(g);
            return $"{Id(g)} fl={(int)g.flags} occ={g.PlatformIsOccupied}/{g.HasEditableOccupant}/{g.HasDriveableOccupant}/{g.OccupantLockState} play={a.isPlaying} {State(a[AnimName(g)])}"
                + $"{Joints(g)} snap={World(Snap(g))} locked={Id(Locked(g))} trig={Id(Trigger(g).carOccupant)} {CarState(Locked(g) ?? Trigger(g).carOccupant)}";
        }

        private static void FixedPre(ModularCarGarage __instance) => Line("pre " + Full(__instance));
        private static void FixedPost(ModularCarGarage __instance) => Line("post " + Full(__instance));
        private static void Moved(ModularCarGarage __instance, System.Reflection.MethodBase __originalMethod) => Line($"{__originalMethod.Name} {Full(__instance)}");

        private static void Frame() => Playing("update");
        private static void Late() => Playing("late");

        /// A playing lift's animation time where the frame's scripts run: which loop moved it.
        private static void Playing(string at)
        {
            foreach (var kv in Scenario.Tags)
                if (kv.Value is ModularCarGarage g && !g.IsDestroyed && Anim(g).isPlaying)
                    Line($"{at} {Id(g)} now={H(Time.time)} {State(Anim(g)[AnimName(g)])}");
        }

        private static void Car(BaseModularVehicle __instance)
        {
            if (__instance is ModularCar c && Scenario.Tags.ContainsValue(c))
                Line($"car {CarState(c)} fl={(int)c.flags} edit={c.IsEditableNow}");
        }

        private static void Touched(VehicleLiftOccupantTrigger __instance, BaseEntity ent, System.Reflection.MethodBase __originalMethod) =>
            Line($"{__originalMethod.Name} {Id(__instance.gameObject.ToBaseEntity())} by={Id(ent)} trig={Id(__instance.carOccupant)}");

        public static void Dump(ConsoleSystem.Arg arg)
        {
            if (_out == null || !(Scenario.Find(arg.GetString(0)) is ModularCarGarage g)) { arg.ReplyWith("rsf.dumplift: no lift, or RSF_TAP_LIFT unset"); return; }
            var a = Anim(g);
            var s = a[AnimName(g)];
            Line($"clip {s.clip.name} length={H(s.length)} legacy={s.clip.legacy} rate={H(s.clip.frameRate)} clipwrap={s.clip.wrapMode} wrap={s.wrapMode} animwrap={a.wrapMode} "
                + $"physics={a.animatePhysics} culling={a.cullingType} auto={a.playAutomatically} fixed={H(Time.fixedDeltaTime)} moveTime={H((float)AccessTools.Field(typeof(ModularCarGarage), "liftMoveTime").GetValue(g))} "
                + $"down={H((Vector3)AccessTools.Field(typeof(ModularCarGarage), "downPos").GetValue(g))} active={g.gameObject.activeSelf}");
            var inv = g.transform;
            foreach (var t in new[] { Lift(g), Snap(g), Trigger(g).transform })
                Line($"rel {t.name} {H(inv.InverseTransformPoint(t.position))};{H(Quaternion.Inverse(inv.rotation) * t.rotation)} world={World(t)} scale={H(t.lossyScale)} local={H(t.localPosition)};{H(t.localRotation)}");
            Line($"root {World(inv)}");
            var times = Enumerable.Range(0, 257).Select(i => i / 256f).Concat(Enumerable.Range(1, 72).Select(i => i * 0.0137f));
            foreach (var time in times)
            {
                s.enabled = true;
                s.weight = 1f;
                s.time = time;
                a.Sample();
                Line($"sample {H(time)}{Joints(g)} lift={World(Lift(g))} snap={World(Snap(g))} zone={World(Trigger(g).transform)}");
            }
            arg.ReplyWith("rsf.dumplift ok");
        }
    }
}
