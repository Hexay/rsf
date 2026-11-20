using System;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RidableHorse in the vehicle dump (docs/server/VEHICLES.md § Horses):
    /// ` r=currentGait:currentStamina:currentMaxStamina:throttleInput:steerInput:steerInputDownTime:sprintInputHoldTime:lastDuckTapTime:duckDoubleTapped:nextTerrainCheckTime:onIdealTerrain:nextGroundNormalCheckTime:nextAutoAvoidanceCheckTime:currentAvoidanceState:lastMovingTime:lastRoughTerrainTime:isStanding:nextStandTime:lastRiddenTime:wasSleeping:currentBreedIndex`
    /// then the body's side the world check pins:
    /// ` p=IsSleeping:|linearVelocity|:isGrounded:normalVariation:position.x:position.z:avoidanceSteeringInput:Dot(velocity, forward):|angularVelocity|:IsStandCollisionClear`.
    /// `rsf.breeds <horse>` logs `[rsf-tap] breed <i> <maxSpeed> <maxHealth> <maxStamina> <staminaDrain>`.
    /// `rsf.horsegive <horse> <equipment|storage> <shortname> [slot]` moves a new item in and
    /// `rsf.horsetake <horse> <equipment|storage> <shortname> <player>` one out to the player's main
    /// (both `MarkDirty` → OnInventoryDirty → EquipmentUpdate); `rsf.horseloot <horse> <player>
    /// <panel>` runs SERVER_OpenLoot with the panel string (its IsVisible guard skipped).
    /// </summary>
    internal static class ScenarioHorse
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("horsegive", "<horse> <equipment|storage> <shortname> [slot]", Give));
            add(cmd("horsetake", "<horse> <equipment|storage> <shortname> <player>", Take));
            add(cmd("horseloot", "<horse> <player> <panel>", Loot));
        }

        private static ItemContainer Inv(RidableHorse r, string which) =>
            F(r, which == "storage" ? "storageInventory" : "equipmentInventory") as ItemContainer;

        private static void Give(ConsoleSystem.Arg arg)
        {
            var def = ItemManager.FindItemDefinition(arg.GetString(2));
            if (!(Scenario.Find(arg.GetString(0)) is RidableHorse r) || def == null) { arg.ReplyWith("rsf.horsegive: no horse/item"); return; }
            var item = ItemManager.Create(def, 1);
            var ok = item.MoveToContainer(Inv(r, arg.GetString(1)), arg.GetInt(3, -1));
            if (!ok) item.Remove();
            arg.ReplyWith($"rsf.horsegive {arg.GetString(2)} -> {ok}");
        }

        private static void Take(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is RidableHorse r) || !(Scenario.Find(arg.GetString(3)) is BasePlayer p)) { arg.ReplyWith("rsf.horsetake: no horse/player"); return; }
            var item = Inv(r, arg.GetString(1))?.itemList.Find(i => i.info.shortname == arg.GetString(2));
            var ok = item != null && item.MoveToContainer(p.inventory.containerMain);
            arg.ReplyWith($"rsf.horsetake {item?.info.shortname} -> {ok}");
        }

        private static void Loot(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is RidableHorse r) || !(Scenario.Find(arg.GetString(1)) is BasePlayer p)) { arg.ReplyWith("rsf.horseloot: no horse/player"); return; }
            var text = System.Text.Encoding.UTF8.GetBytes(arg.GetString(2));
            var buf = new byte[4 + text.Length];
            BitConverter.GetBytes((uint)text.Length).CopyTo(buf, 0);
            text.CopyTo(buf, 4);
            var read = Facepunch.Pool.Get<Network.NetRead>();
            // NetRead.Init and the Span overloads can't be named against the tap's mscorlib refs
            var stream = Facepunch.Pool.Get<BufferStream>();
            AccessTools.Method(typeof(BufferStream), "Initialize", new[] { typeof(byte[]), typeof(int) }).Invoke(stream, new object[] { buf, -1 });
            AccessTools.Field(typeof(Network.NetRead), "stream").SetValue(read, stream);
            var msg = new BaseEntity.RPCMessage { connection = p.net?.connection, player = p, read = read };
            AccessTools.Method(typeof(RidableHorse), "SERVER_OpenLoot").Invoke(r, new object[] { msg });
            arg.ReplyWith($"rsf.horseloot {arg.GetString(2)} -> {p.inventory.loot.entitySource == r}");
        }
        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static object F(object o, string name) => o == null ? null : AccessTools.Field(o.GetType(), name)?.GetValue(o);

        public static string State(RidableHorse r)
        {
            float G(string n) => F(r, n) is float x ? x : 0f;
            string Bo(string n) => (F(r, n) is bool x && x).ToString();
            int I(string n) => F(r, n) is Enum e ? Convert.ToInt32(e) : F(r, n) is int x ? x : 0;
            var rb = r.rigidBody;
            var v = rb == null ? Vector3.zero : rb.linearVelocity;
            var p = r.transform.position;
            return $"r={(int)r.currentGait}:{B(G("currentStamina"))}:{B(G("currentMaxStamina"))}:{B(G("throttleInput"))}:{B(G("steerInput"))}"
                + $":{B(G("steerInputDownTime"))}:{B(G("sprintInputHoldTime"))}:{B(G("lastDuckTapTime"))}:{Bo("duckDoubleTapped")}"
                + $":{B(G("nextTerrainCheckTime"))}:{Bo("onIdealTerrain")}:{B(G("nextGroundNormalCheckTime"))}:{B(G("nextAutoAvoidanceCheckTime"))}"
                + $":{I("currentAvoidanceState")}:{B(G("lastMovingTime"))}:{B(G("lastRoughTerrainTime"))}:{r.isStanding}:{B(G("nextStandTime"))}"
                + $":{B(G("lastRiddenTime"))}:{Bo("wasSleeping")}:{I("currentBreedIndex")}"
                + $" p={(rb != null && rb.IsSleeping())}:{B(v.magnitude)}:{r.isGrounded}:{B(r.normalVariation)}:{B(p.x)}:{B(p.z)}"
                + $":{I("avoidanceSteeringInput")}:{B(Vector3.Dot(v, r.transform.forward))}:{B(rb == null ? 0f : rb.angularVelocity.magnitude)}:{r.IsStandCollisionClear()}";
        }

        public static void Breeds(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is RidableHorse r)) { arg.ReplyWith("rsf.breeds: no horse " + arg.GetString(0)); return; }
            var breeds = F(r, "breeds") as HorseBreed[] ?? new HorseBreed[0];
            for (var i = 0; i < breeds.Length; i++)
                Debug.Log($"[rsf-tap] breed {i} {B(breeds[i].maxSpeed)} {B(breeds[i].maxHealth)} {B(breeds[i].maxStamina)} {B(breeds[i].staminaDrain)}");
            arg.ReplyWith($"rsf.breeds {breeds.Length}");
        }
    }
}
