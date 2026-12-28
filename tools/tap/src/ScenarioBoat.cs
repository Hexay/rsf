using System;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Player boat scenarios (docs/server/VEHICLES.md § Player boats):
    /// `rsf.bbsat <tag> <station> <prefab> <u> <v> <w> [yaw] [block tag]` spawns an unparented piece at the station's
    /// `BuildArea`-local (u, v, w) (±0.5 = its faces), yawed off the area; a building
    /// block gets a fresh building id (Planner.DoBuild's `AttachToBuilding`), so one block is a
    /// singular building, or joins `block tag`'s. `FinishBuilding` then makes the boat (`rsf.call <station> FinishBuilding`).
    /// `rsf.dumpboat` logs `[rsf-tap] pboat <tag> <flags> <steering> <cachedPlayersAboard>
    /// <approxTimestampNoPlayersAboard> <powerDownGraceExpireTimestamp> <health> <maxHealth>` per live
    /// tagged PlayerBoat, then ` <tag>=<flags>` per tagged Sail / SmallEngine.
    /// </summary>
    internal static class ScenarioBoat
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("bbsat", "<tag> <station> <prefab> <u> <v> <w> [yaw]", At));
            add(cmd("dumpboat", "", Dump));
        }

        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static object F(object o, string name) => o == null ? null : AccessTools.Field(o.GetType(), name)?.GetValue(o);

        private static void At(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(1)) is BoatBuildingStation s)) { arg.ReplyWith("rsf.bbsat: no station " + arg.GetString(1)); return; }
            var area = s.BuildArea.transform;
            var p = area.TransformPoint(new Vector3(arg.GetFloat(3), arg.GetFloat(4), arg.GetFloat(5)));
            var rot = Quaternion.Euler(0f, area.rotation.eulerAngles.y + arg.GetFloat(6, 0f), 0f);
            var e = GameManager.server.CreateEntity(arg.GetString(2), p, rot);
            if (e == null) { arg.ReplyWith("rsf.bbsat: no prefab " + arg.GetString(2)); return; }
            e.Spawn();
            if (e is BuildingBlock b)
                b.AttachToBuilding(Scenario.Find(arg.GetString(7)) is BuildingBlock with ? with.buildingID : BuildingManager.server.NewBuildingID());
            Scenario.Tags[arg.GetString(0)] = e;
            arg.ReplyWith($"rsf.bbsat {arg.GetString(0)} = {e.net.ID.Value} at {p.x:F3},{p.y:F3},{p.z:F3} area {area.position} {area.lossyScale}");
        }

        private static void Dump(ConsoleSystem.Arg arg)
        {
            foreach (var kv in Scenario.Tags)
            {
                if (!(kv.Value is PlayerBoat b)) continue;
                if (b.IsDestroyed) { Debug.Log($"[rsf-tap] pboat {kv.Key} gone"); continue; }
                float G(string n) => F(b, n) is float x ? x : 0f;
                var parts = "";
                foreach (var kp in Scenario.Tags)
                    if ((kp.Value is Sail || kp.Value is SmallEngine) && !kp.Value.IsDestroyed) parts += $" {kp.Key}={(int)kp.Value.flags}";
                Debug.Log($"[rsf-tap] pboat {kv.Key} {(int)b.flags} {B(b.steering)} {F(b, "cachedPlayersAboard")} {B(G("approxTimestampNoPlayersAboard"))}"
                    + $" {B(G("powerDownGraceExpireTimestamp"))} {B(b.health)} {B(b.MaxHealth())}{parts}");
            }
        }
    }
}
