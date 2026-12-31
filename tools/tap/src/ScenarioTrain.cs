using System;
using System.Collections;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// `rsf.dumptrain` — `[rsf-tap] train <tag> <cars>:<index>:<backwards> <flags> <health> <trackSpeed>:<prevTrackSpeed>:<TotalForces>:<TotalMass>
    /// <position> <rotation> <FrontWheelSplineDist> <sleeping> <static state front>:<rear> f=<trains>:<statics>:<bodies> r=…` (floats as
    /// bits; `f`/`r`: what the car's own end triggers hold) per live tagged train car; `gone` for a destroyed one.
    /// `rsf.trainspeed <tag> <m/s>` — its train's `trackSpeed`.
    /// </summary>
    internal static class ScenarioTrain
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("dumptrain", "", Dump));
            add(cmd("trainspeed", "<car> <m/s>", Speed));
        }

        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static object F(object o, string name) => AccessTools.Field(o.GetType(), name).GetValue(o);

        private static int Count(object set) => set == null ? 0 : ((IEnumerable)set).Cast<object>().Count();

        private static string Held(TriggerTrainCollisions t) =>
            t == null ? "-" : $"{Count(t.trainContents)}:{Count(t.staticContents)}:{Count(t.otherRigidbodyContents)}";

        /// `T <flags> <ore>:<fuel> <lootTypeIndex> <active car's tag>`
        private static string Tower(CoalingTower w)
        {
            int Held(string storage) => ((StorageContainer)AccessTools.Method(typeof(CoalingTower), storage).Invoke(w, null))?.inventory?.itemList.Sum(i => i.amount) ?? 0;
            var active = AccessTools.Method(typeof(CoalingTower), "GetActiveTrainCar").Invoke(w, null) as BaseEntity;
            var tag = active == null ? "-" : Scenario.Tags.Where(k => k.Value == active).Select(k => k.Key).FirstOrDefault() ?? "-";
            int loot = (NetworkedProperty<int>)F(w, "LootTypeIndex");
            return $"T {(int)w.flags} {Held("GetOreStorage")}:{Held("GetFuelStorage")} {loot} {tag}";
        }

        private static void Dump(ConsoleSystem.Arg arg)
        {
            var n = 0;
            foreach (var kv in Scenario.Tags.OrderBy(k => k.Key, StringComparer.Ordinal))
            {
                if (kv.Value is CoalingTower w) { Debug.Log($"[rsf-tap] train {kv.Key} {Tower(w)}"); n++; continue; }
                if (!(kv.Value is TrainCar c)) continue;
                if (c.IsDestroyed) { Debug.Log($"[rsf-tap] train {kv.Key} gone"); continue; }
                var t = c.completeTrain;
                var p = c.transform.position;
                var q = c.transform.rotation;
                Debug.Log($"[rsf-tap] train {kv.Key} {t.NumTrainCars}:{t.IndexOf(c)}:{(t.GetIsCoupledBackwards(c) ? 1 : 0)} {(int)c.flags} {B(c.health)}"
                    + $" {B((float)F(t, "trackSpeed"))}:{B((float)F(t, "prevTrackSpeed"))}:{B(t.TotalForces)}:{B(t.TotalMass)}"
                    + $" {B(p.x)}:{B(p.y)}:{B(p.z)} {B(q.x)}:{B(q.y)}:{B(q.z)}:{B(q.w)} {B(c.FrontWheelSplineDist)} {(c.rigidBody.IsSleeping() ? 1 : 0)}"
                    + $" {Convert.ToInt32(F(t, "staticCollidingAtFront"))}:{Convert.ToInt32(F(t, "staticCollidingAtRear"))}"
                    + $" f={Held(c.FrontCollisionTrigger)} r={Held(c.RearCollisionTrigger)}");
                n++;
            }
            arg.ReplyWith($"rsf.dumptrain {n}");
        }

        private static void Speed(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is TrainCar c)) { arg.ReplyWith("rsf.trainspeed: no car " + arg.GetString(0)); return; }
            AccessTools.Field(typeof(CompleteTrain), "trackSpeed").SetValue(c.completeTrain, arg.GetFloat(1));
            arg.ReplyWith($"rsf.trainspeed {arg.GetString(0)}");
        }
    }
}
