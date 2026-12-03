using System;
using System.Linq;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Vehicle scenario commands (docs/server/VEHICLES.md § Engines and fuel):
    /// `rsf.input <player> <buttons> [mouseDx] [pitch,yaw]` — one client tick's input for a connectionless bot:
    /// `serverInput.Flip` with `buttons` (BUTTON names joined by `|`, `-` for none), a mouse delta and aim angles (else kept),
    /// then `GetMounted().PlayerServerInput` as `BasePlayer.OnReceiveTick` does;
    /// `rsf.fuel <vehicle> <amount>` — `GetFuelSystem().AddFuel`;
    /// `rsf.dumpveh` — `[rsf-tap] veh <tag> <type> <flags> <fuel> <pendingFuel> <nextFuelCheckTime>
    /// <cachedHasFuel> <throttle> <brake> <health> <driver net id|0> <GetSpeed> <steer> <engines>` (floats
    /// as bits) per live tagged vehicle; `engines`: [Engines], a helicopter's [Heli], a boat's [Boat],
    /// a submarine's [Sub], a train engine's [Train].
    /// </summary>
    internal static class ScenarioInput
    {
        public static void Register(Action<ConsoleSystem.Command> add, Func<string, string, Action<ConsoleSystem.Arg>, ConsoleSystem.Command> cmd)
        {
            add(cmd("input", "<player> <buttons|-> [mouseDx]", Input));
            add(cmd("fuel", "<vehicle> <amount>", Fuel));
            add(cmd("dumpveh", "", Dump));
            add(cmd("torpedo", "<sub> <amount>", Torpedo));
            add(cmd("breeds", "<horse>", ScenarioHorse.Breeds));
        }

        /// `rsf.torpedo <sub> <n>`: n torpedoes into `GetTorpedoContainer()`.
        private static void Torpedo(ConsoleSystem.Arg arg)
        {
            var c = (Scenario.Find(arg.GetString(0)) as BaseSubmarine)?.GetTorpedoContainer();
            var def = ItemManager.FindItemDefinition("submarine.torpedo.straight");
            if (c == null || def == null) { arg.ReplyWith("rsf.torpedo: no torpedo storage " + arg.GetString(0)); return; }
            var item = ItemManager.Create(def, arg.GetInt(1, 1));
            var ok = item.MoveToContainer(c.inventory);
            if (!ok) item.Remove();
            arg.ReplyWith($"rsf.torpedo {ok}");
        }

        private static void Input(ConsoleSystem.Arg arg)
        {
            if (!(Scenario.Find(arg.GetString(0)) is BasePlayer p)) { arg.ReplyWith("rsf.input: no player " + arg.GetString(0)); return; }
            var buttons = 0;
            foreach (var name in arg.GetString(1).Split('|'))
                if (name != "-" && name.Length > 0) buttons |= (int)(BUTTON)Enum.Parse(typeof(BUTTON), name, true);
            var aim = p.serverInput.current.aimAngles;
            var a = arg.GetString(3).Split(',');
            if (a.Length == 2) aim = new Vector3(float.Parse(a[0], System.Globalization.CultureInfo.InvariantCulture), float.Parse(a[1], System.Globalization.CultureInfo.InvariantCulture), 0f);
            var msg = new InputMessage { ShouldPool = false, buttons = buttons, mouseDelta = new Vector3(arg.GetFloat(2), 0f, 0f), aimAngles = aim };
            p.serverInput.Flip(msg);
            var m = p.GetMounted();
            if (m != null) m.PlayerServerInput(p.serverInput, p);
            arg.ReplyWith($"rsf.input {buttons} -> {(m == null ? 0 : m.net.ID.Value)}");
        }

        private static void Fuel(ConsoleSystem.Arg arg)
        {
            var target = Scenario.Find(arg.GetString(0));
            var fs = (target as BaseVehicle)?.GetFuelSystem() ?? (target as DiverPropulsionVehicle)?.GetFuelSystem()
                ?? F(target as SmallEngine, "fuelSystem") as IFuelSystem;
            if (fs == null) { arg.ReplyWith("rsf.fuel: no fuel system " + arg.GetString(0)); return; }
            fs.AddFuel(arg.GetInt(1));
            arg.ReplyWith($"rsf.fuel {fs.GetFuelAmount()}");
        }

        private static string B(float f) => $"0x{BitConverter.ToUInt32(BitConverter.GetBytes(f), 0):x8}";

        private static object F(object o, string name) => o == null ? null : AccessTools.Field(o.GetType(), name)?.GetValue(o);

        private static void Dump(ConsoleSystem.Arg arg)
        {
            var n = 0;
            foreach (var kv in Scenario.Tags.OrderBy(k => k.Key, StringComparer.Ordinal))
            {
                if (kv.Value is DiverPropulsionVehicle d && !d.IsDestroyed) { Debug.Log($"[rsf-tap] veh {kv.Key} {Dpv(d)}"); n++; continue; }
                if (kv.Value is MLRS ml && !ml.IsDestroyed) { Debug.Log($"[rsf-tap] veh {kv.Key} {Mlrs(ml)}"); n++; continue; }
                if (!(kv.Value is BaseVehicle v)) continue;
                if (v.IsDestroyed) { Debug.Log($"[rsf-tap] veh {kv.Key} gone"); continue; }
                var fs = v.GetFuelSystem();
                var amount = fs == null ? -1 : fs.GetFuelAmount();
                var pending = F(fs, "pendingFuel") is float pf ? pf : 0f;
                var next = F(fs, "nextFuelCheckTime") is float nf ? nf : 0f;
                var cached = F(fs, "cachedHasFuel") is bool cb && cb;
                var g = v as GroundVehicle;
                var throttle = g != null ? g.GetThrottleInput() : 0f;
                var brake = g != null ? g.GetBrakeInput() : 0f;
                var car = v as ModularCar;
                var steer = car != null ? car.GetSteerInput() : F(v, "_steer") is float st ? st : 0f;
                Debug.Log($"[rsf-tap] veh {kv.Key} {v.GetType().Name} {(int)v.flags} {amount} {B(pending)} {B(next)} {cached} {B(throttle)} {B(brake)} {B(v.health)} {(v.GetDriver() == null ? 0 : v.GetDriver().net.ID.Value)}"
                    + $" {B(g != null ? g.GetSpeed() : 0f)} {B(steer)} {(v is PlayerHelicopter h ? Heli(h) : v is RidableHorse rh ? ScenarioHorse.State(rh) : v is Kayak ky ? KayakState(ky) : v is BaseBoat bb ? Boat(bb) : v is BaseSubmarine sb ? Sub(sb) : v is TrainEngine te ? Train(te) : v is BatteringRam br ? Ram(br) : v is Bike bk && bk.CanSprint ? $"k={B(bk.SprintPercentRemaining)}:{B(fs.GetFuelFraction())}" : Engines(car))}{(v is MotorRowboat mb ? " " + MotorBoat(mb, fs) : "")}");
                n++;
            }
            arg.ReplyWith($"rsf.dumpveh {n}");
        }

        /// `r=headFlags:headHealth` (the ram's `GetHead()`; `-` without one).
        private static string Ram(BatteringRam r)
        {
            var h = r.GetHead();
            return h == null ? "r=-" : $"r={(int)h.flags}:{B(h.health)}";
        }

        /// `MLRS <flags> <health> m=UserTargetHitPos(xyz):TrueHitPos(xyz):hRotator.eulerAngles.y:vRotator.localEulerAngles.x:CurGravityMultiplier:RocketAmmoCount:IsRealigning:nextRocketIndex:radiusModIndex`.
        private static string Mlrs(MLRS m)
        {
            string V(Vector3 v) => $"{B(v.x)}:{B(v.y)}:{B(v.z)}";
            var h = (Transform)F(m, "hRotator");
            var v = (Transform)F(m, "vRotator");
            return $"MLRS {(int)m.flags} {B(m.health)} m={V(m.UserTargetHitPos)}:{V(m.TrueHitPos)}:{B(h.eulerAngles.y)}:{B(v.localEulerAngles.x)}:{B(m.CurGravityMultiplier)}:{m.RocketAmmoCount}:{m.IsRealigning}:{F(m, "nextRocketIndex")}:{F(m, "radiusModIndex")}";
        }

        /// `h=throttle:roll:yaw:pitch:groundControl:lastPlayerInputTime:lastEngineOnTime`.
        private static string Heli(PlayerHelicopter h)
        {
            var s = F(h, "currentInputState");
            float G(object o, string n) => F(o, n) is float x ? x : 0f;
            var heli = $"h={B(G(s, "throttle"))}:{B(G(s, "roll"))}:{B(G(s, "yaw"))}:{B(G(s, "pitch"))}:{F(s, "groundControl")}:{B(G(h, "lastPlayerInputTime"))}:{B(G(h, "lastEngineOnTime"))}";
            // the attack heli's pod: ` a=GetRocketAmount:rocketsSinceReload:HasFlareAmmo`
            var r = (h as AttackHelicopter)?.GetRockets();
            return r == null ? heli : $"{heli} a={r.GetRocketAmount()}:{F(r, "rocketsSinceReload")}:{r.HasFlareAmmo()}{Turret((h as AttackHelicopter).GetTurret())}";
        }

        /// An armed attack heli turret: ` g=GunState:ClipAmmo:InventoryAmmo:lastSentX:lastSentY:GunXAngle:GunYAngle`.
        private static string Turret(AttackHelicopterTurret t)
        {
            if (t == null || t.GetAttachedHeldEntity() == null) return "";
            float G(string n) => F(t, n) is float x ? x : 0f;
            return $" g={(int)t.GunState}:{t.ClipAmmo}:{t.InventoryAmmo}:{B(G("lastSentX"))}:{B(G("lastSentY"))}:{B(t.GunXAngle)}:{B(t.GunYAngle)}";
        }

        /// A DPV (a BaseMountable) in the vehicle line's columns: throttle = `ThrottleInput`, brake 0,
        /// driver = its rider, speed 0, steer = `SteerInput`, then `d=UpDownInput:timeSinceLastUsed`.
        private static string Dpv(DiverPropulsionVehicle d)
        {
            var fs = d.GetFuelSystem();
            var pending = F(fs, "pendingFuel") is float pf ? pf : 0f;
            var next = F(fs, "nextFuelCheckTime") is float nf ? nf : 0f;
            var cached = F(fs, "cachedHasFuel") is bool cb && cb;
            var since = F(d, "timeSinceLastUsed") is TimeSince t ? (float)t : 0f;
            var rider = d.GetMounted();
            return $"DiverPropulsionVehicle {(int)d.flags} {fs.GetFuelAmount()} {B(pending)} {B(next)} {cached} {B(d.ThrottleInput)} {B(0f)} {B(d.health)} {(rider == null ? 0 : rider.net.ID.Value)}"
                + $" {B(0f)} {B(d.SteerInput)} d={B(d.UpDownInput)}:{B(since)}";
        }

        /// `mb=storageid:fuelStorageID` (MotorRowboat.Save's), each as an offset from the boat's net id; `-` unset.
        private static string MotorBoat(MotorRowboat b, IFuelSystem fs)
        {
            string Off(NetworkableId id) => id.Value == 0 ? "-" : ((long)id.Value - (long)b.net.ID.Value).ToString();
            return $"mb={Off(b.storageUnitInstance.uid)}:{Off(fs.GetInstanceID())}";
        }

        /// `b=steering:gasPedal:lastHadDriverTime:targetGasPedal` (absent fields 0).
        private static string Boat(BaseBoat b)
        {
            float G(string n) => F(b, n) is float x ? x : 0f;
            return $"b={B(b.steering)}:{B(b.gasPedal)}:{B(G("lastHadDriverTime"))}:{B(G("targetGasPedal"))}";
        }

        /// `y=playerPaddleCooldowns[0]:[1]:timeSinceLastUsed:<fixedDragUpdate cooldown:cachedValue | ->`.
        private static string KayakState(Kayak k)
        {
            float S(object o) => o is TimeSince t ? (float)t : 0f;
            var cd = F(k, "playerPaddleCooldowns") as TimeSince[];
            var drag = F(k, "fixedDragUpdate");
            var d = drag == null ? "-" : $"{B(S(F(drag, "cooldown")))}:{B(F(drag, "cachedValue") is float c ? c : 0f)}";
            return $"y={B(S(cd?[0]))}:{B(S(cd?[1]))}:{B(S(F(k, "timeSinceLastUsed")))}:{d}";
        }

        /// `s=_throttle:_upDown:_rudder:_oxygen:curSubDepthY:timeSinceLastUsed`.
        private static string Sub(BaseSubmarine s)
        {
            float G(string n) => F(s, n) is float x ? x : 0f;
            var since = F(s, "timeSinceLastUsed") is TimeSince t ? (float)t : 0f;
            return $"s={B(G("_throttle"))}:{B(G("_upDown"))}:{B(G("_rudder"))}:{B(G("_oxygen"))}:{B(G("curSubDepthY"))}:{B(since)}";
        }

        /// `t=CurThrottleSetting:buttonHoldTime:trackSpeed:localTrackSelection:FuelAmountSync:NumConnectedCarsSync:LinedUpToUnloadSync`.
        private static string Train(TrainEngine t)
        {
            float G(string n) => F(t, n) is float x ? x : 0f;
            int I(string n) => F(t, n) is int x ? x : F(t, n) is Enum e ? Convert.ToInt32(e) : 0;
            return $"t={(int)t.CurThrottleSetting}:{B(G("buttonHoldTime"))}:{B(t.GetTrackSpeed())}:{I("localTrackSelection")}"
                + $":{I("__sync_FuelAmountSync")}:{I("__sync_NumConnectedCarsSync")}:{I("__sync_LinedUpToUnloadSync")}";
        }

        /// `e=` per engine module `IsUsable:accel:top:economy:overall`, its storage's
        /// `isUsable:accel:top:economy` and each part `slot@itemid@condition` (`-` for none).
        private static string Engines(ModularCar car)
        {
            if (car == null) return "-";
            var mods = car.AttachedModuleEntities.OfType<VehicleModuleEngine>().Select(m =>
            {
                var s = m.children.OfType<Rust.Modular.EngineStorage>().FirstOrDefault();
                var parts = s == null ? "-" : string.Join(",", s.inventory.itemList.OrderBy(i => i.position).Select(i => $"{i.position}@{i.info.itemid}@{B(i.condition)}"));
                var st = s == null ? "-" : $"{s.isUsable}:{B(s.accelerationBoostPercent)}:{B(s.topSpeedBoostPercent)}:{B(s.fuelEconomyBoostPercent)}";
                return $"{m.IsUsable}:{B(m.PerformanceFractionAcceleration)}:{B(m.PerformanceFractionTopSpeed)}:{B(m.PerformanceFractionFuelEconomy)}:{B(m.OverallPerformanceFraction)}/{st}/{parts}";
            });
            return "e=" + string.Join(";", mods);
        }
    }
}
