using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Text;
using HarmonyLib;
using Rust.Ai.Gen2;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// The wall-clock ticks of world systems whose phase the save does not carry, into rand.jsonl:
    /// {"t","clock":kind,"ent",…} with dt as f32 bits. turret: AutoTurret.IdleTick's dt and,
    /// when it retargeted, the Random state before ("s0"); turret_send: a SendAimDir invoke run;
    /// decay: MonumentBlocker.DecayTick's lastDecayTick; vending: NPCVendingMachine.HourCheck's
    /// lastHourCheck; horse_decay: a RidableHorse.HorseDecay run with MaxHealth ("max") and the
    /// unsaved lastRiddenTime, lastEatTime, nextDecayTime ("unsaved"); relations: RelationshipUpdateQueue
    /// updates per SteamID ("user") with realtime ("rt"); loot: LootContainer.StartLootRefreshCountdown's
    /// length ("dt"); dung: a livestock dung timer's start, its duration ("dt"); terrain: a player's
    /// AntiHack terrain time slice ("user", "ent", "f"). Batched per frame and dt ("ids"): spoil,
    /// FoodSpoilingWorkQueue.RunJob's lastUpdated per item uid (0 on an item's first run); needs,
    /// LivestockNeedsQueue.RunJob's lastNeedsTick with TickNeeds' AI inputs ("flags"); happiness,
    /// FarmableAnimalNeedsWorkQueue.RunJob's lastHappinessTick (not consumed yet). Consumed
    /// by tools/replay clock_ticks.rs (rsf_server::clocks).
    /// </summary>
    internal static class ClockTap
    {
        private static FieldInfo _decayTick, _spoilLast, _needsTick, _happyTick, _timeSinceTime, _pendingImpact;

        public static void Arm(Harmony harmony)
        {
            var patched = 0;
            void Patch(Type type, string method, string prefix, string finalizer = null)
            {
                var m = type == null ? null : AccessTools.Method(type, method);
                if (m == null) { Debug.LogWarning($"[rsf-tap] clock site missing: {type?.Name}.{method}"); return; }
                harmony.Patch(m, prefix: new HarmonyMethod(typeof(ClockTap), prefix),
                    finalizer: finalizer == null ? null : new HarmonyMethod(typeof(ClockTap), finalizer));
                patched++;
            }
            var spoil = typeof(ItemModFoodSpoiling.FoodSpoilingWorkQueue);
            var needs = typeof(LivestockAnimal.LivestockNeedsQueue);
            _decayTick = AccessTools.Field(typeof(MonumentBlocker), "lastDecayTick");
            _spoilLast = AccessTools.Field(spoil, "lastUpdated");
            _needsTick = AccessTools.Field(typeof(LivestockAnimal), "lastNeedsTick");
            _timeSinceTime = _decayTick == null ? null : AccessTools.Field(_decayTick.FieldType, "time");
            Patch(typeof(AutoTurret), "IdleTick", nameof(IdlePrefix), nameof(IdleFinalizer));
            Patch(typeof(AutoTurret), "SendAimDir", nameof(SendPrefix));
            Patch(typeof(MonumentBlocker), "DecayTick", nameof(DecayPrefix));
            Patch(spoil, "RunJob", nameof(SpoilPrefix));
            Patch(needs, "RunJob", nameof(NeedsPrefix));
            _happyTick = AccessTools.Field(typeof(FarmableAnimal), "lastHappinessTick");
            Patch(typeof(FarmableAnimal.FarmableAnimalNeedsWorkQueue), "RunJob", nameof(HappinessPrefix));
            _hourCheck = AccessTools.Field(typeof(NPCVendingMachine), "lastHourCheck");
            _canPrice = AccessTools.PropertyGetter(typeof(NPCVendingMachine), "CanApplyDynamicPricing");
            Patch(typeof(NPCVendingMachine), "HourCheck", nameof(HourPrefix));
            _ridden = AccessTools.Field(typeof(RidableHorse), "lastRiddenTime");
            _eaten = AccessTools.Field(typeof(RidableHorse), "lastEatTime");
            _nextDecay = AccessTools.Field(typeof(RidableHorse), "nextDecayTime");
            Patch(typeof(RidableHorse), "HorseDecay", nameof(HorsePrefix));
            _acquaintance = AccessTools.Field(typeof(BasePlayer), "lastAcquaintanceUpdate");
            Patch(typeof(BasePlayer.RelationshipUpdateQueue), "RunJob", nameof(RelationsPrefix));
            _lootLength = AccessTools.Field(typeof(LootContainer), "currentLootCountdownLength");
            Patch(typeof(LootContainer), "StartLootRefreshCountdown", nameof(LootPrefix), nameof(LootFinalizer));
            _timerOwner = AccessTools.Field(typeof(PersistentTimer), "owner");
            Patch(typeof(PersistentTimer), "Start", nameof(TimerPrefix));
            Patch(typeof(global::AntiHack), "ValidateAgainstTerrain", nameof(TerrainPrefix));
            Patch(typeof(GroundVehicle), "DoCollisionDamage", nameof(CollisionPrefix));
            Patch(typeof(ModularCar), "DoCollisionDamage", nameof(CollisionPrefix));
            _pendingImpact = AccessTools.Field(typeof(BaseHelicopter), "pendingImpactDamage");
            Patch(typeof(BaseHelicopter), "DelayedImpactDamage", nameof(HeliImpactPrefix));
            Debug.Log($"[rsf-tap] clock: {patched} methods patched");
            HerdTap.Arm(harmony);
            FsmQueueTap.Arm(harmony);
            GroupOrderTap.Arm(harmony);
            InventoryClockTap.Arm(harmony);
            TodClockTap.Arm(harmony);
            SamClockTap.Arm(harmony);
            VehicleSleepTap.Arm(harmony);
            FoodSleepTap.Arm(harmony);
        }

        /// `TOD_Sky.Instance.IsNight` (TOD_Sky lives in Assembly-CSharp-firstpass, not referenced).
        private static bool IsNight()
        {
            if (_sky == null)
            {
                var t = AccessTools.TypeByName("TOD_Sky");
                _sky = AccessTools.PropertyGetter(t, "Instance");
                _night = AccessTools.PropertyGetter(t, "IsNight");
            }
            var sky = _sky?.Invoke(null, null);
            return sky != null && (bool)_night.Invoke(sky, null);
        }

        private static MethodInfo _sky, _night;

        /// `(float)TimeSince`: Time.time − its private `time`.
        private static float Since(object timeSince) => Time.time - (float)_timeSinceTime.GetValue(timeSince);

        /// `{"t":<unix>,"tt":<Time.time bits>`: the replay places a tick on vanilla's game clock,
        /// which its sim runs on (rsf.clock), so ticks before the start save drop out.
        internal static string Head() =>
            "{\"t\":" + RandTap.Now() + ",\"tt\":" + ((uint)BitConverter.SingleToInt32Bits(Time.time)).ToString(CultureInfo.InvariantCulture);

        internal static StringBuilder Begin(string kind, string key, ulong id) =>
            new StringBuilder(200).Append(Head()).Append(",\"clock\":\"").Append(kind)
                .Append("\",\"").Append(key).Append("\":").Append(id.ToString(CultureInfo.InvariantCulture));

        internal static StringBuilder Bits(this StringBuilder sb, string key, float v) =>
            sb.Append(",\"").Append(key).Append("\":").Append(((uint)BitConverter.SingleToInt32Bits(v)).ToString(CultureInfo.InvariantCulture));

        internal static void End(StringBuilder sb) => RandTap.Write(sb.Append('}').ToString());

        private static FieldInfo _targetAimDir;

        private static Vector3 TargetAimDir(AutoTurret t) =>
            (Vector3)(_targetAimDir ??= AccessTools.Field(typeof(AutoTurret), "targetAimDir")).GetValue(t);

        internal static StringBuilder Vec(this StringBuilder sb, string key, Vector3 v) =>
            sb.Append(",\"").Append(key).Append("\":[")
                .Append(string.Join(",", new[] { v.x, v.y, v.z }.Select(f => ((uint)BitConverter.SingleToInt32Bits(f)).ToString(CultureInfo.InvariantCulture))))
                .Append(']');

        /// Each tick also carries the idle state before it (`aim0`, `target0`: a window's slice
        /// starts mid-sweep) and `transform.forward` (`fwd`); a retarget, the new `target` (a check
        /// on the port).
        private static void IdlePrefix(AutoTurret __instance, out (Random.State, Vector3, Vector3) __state) =>
            __state = (Random.state, __instance.aimDir, TargetAimDir(__instance));

        private static Exception IdleFinalizer(Exception __exception, AutoTurret __instance, float dt, (Random.State, Vector3, Vector3) __state)
        {
            if (!RandTap.OnMain || __instance?.net == null) return __exception;
            var sb = Begin("turret", "ent", __instance.net.ID.Value).Bits("dt", dt)
                .Vec("aim0", __state.Item2).Vec("target0", __state.Item3).Vec("fwd", __instance.transform.forward);
            if (!Random.state.Equals(__state.Item1)) sb.Append(",\"s0\":").Append(RandTap.Ints(__state.Item1)).Vec("target", TargetAimDir(__instance));
            End(sb);
            return __exception;
        }

        /// The work queues' jobs of one frame with one dt, as one record: {"t","clock","dt","ids",
        /// "flags"?}. Written when the next job differs (so a frame's last batch lands a frame late,
        /// stamped with its own time).
        private static string _kind, _t;
        private static int _frame;
        private static uint _dt;
        private static readonly List<ulong> Ids = new List<ulong>();
        private static readonly List<int> Flags = new List<int>();

        private static void Job(string kind, ulong id, float dt, int? flags)
        {
            var bits = (uint)BitConverter.SingleToInt32Bits(dt);
            if (kind != _kind || Time.frameCount != _frame || bits != _dt) FlushJobs();
            if (_kind == null) (_kind, _frame, _dt, _t) = (kind, Time.frameCount, bits, Head());
            Ids.Add(id);
            if (flags is int f) Flags.Add(f);
        }

        internal static void FlushJobs()
        {
            if (_kind == null) return;
            var sb = new StringBuilder(64 + 8 * Ids.Count).Append(_t).Append(",\"clock\":\"").Append(_kind)
                .Append("\",\"dt\":").Append(_dt.ToString(CultureInfo.InvariantCulture))
                .Append(",\"ids\":[").Append(string.Join(",", Ids.Select(i => i.ToString(CultureInfo.InvariantCulture)))).Append(']');
            if (Flags.Count > 0) sb.Append(",\"flags\":[").Append(string.Join(",", Flags)).Append(']');
            End(sb);
            (_kind, _t) = (null, null);
            Ids.Clear();
            Flags.Clear();
        }

        private static void SendPrefix(AutoTurret __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null) return;
            End(Begin("turret_send", "ent", __instance.net.ID.Value));
        }

        private static void DecayPrefix(MonumentBlocker __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null || _timeSinceTime == null) return;
            End(Begin("decay", "ent", __instance.net.ID.Value).Bits("dt", Since(_decayTick.GetValue(__instance))));
        }

        private static FieldInfo _hourCheck;
        private static MethodInfo _canPrice;

        /// vending: NPCVendingMachine.HourCheck's lastHourCheck, when it applies dynamic pricing.
        private static void HourPrefix(NPCVendingMachine __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null || _hourCheck == null || _canPrice == null || _timeSinceTime == null) return;
            if (!(bool)_canPrice.Invoke(__instance, null)) return;
            End(Begin("vending", "ent", __instance.net.ID.Value).Bits("dt", Since(_hourCheck.GetValue(__instance))));
        }

        private static FieldInfo _ridden, _eaten, _nextDecay;

        private static void HorsePrefix(RidableHorse __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null || _ridden == null || _eaten == null || _nextDecay == null) return;
            var unsaved = new Vector3((float)_ridden.GetValue(__instance), (float)_eaten.GetValue(__instance), (float)_nextDecay.GetValue(__instance));
            End(Begin("horse_decay", "ent", __instance.net.ID.Value).Bits("max", __instance.MaxHealth()).Vec("unsaved", unsaved));
        }

        private static FieldInfo _acquaintance;

        /// relations: a RelationshipUpdateQueue job that runs UpdateAcquaintancesFor (its
        /// lastAcquaintanceUpdate ≥ 1 s), keyed by SteamID, with realtimeSinceStartup ("rt").
        private static void RelationsPrefix(BasePlayer entity)
        {
            if (!RandTap.OnMain || entity == null || _acquaintance == null || _timeSinceTime == null) return;
            var dt = Since(_acquaintance.GetValue(entity));
            if (dt < 1f) return;
            End(Begin("relations", "user", (ulong)entity.userID).Bits("dt", dt).Bits("rt", Time.realtimeSinceStartup));
        }

        private static FieldInfo _lootLength;

        private static void LootPrefix() { }

        /// loot: a LootContainer's refresh countdown started, its length as "dt" and the contents
        /// SpawnLoot just made as "pairs" [uid, itemid as uint].
        private static Exception LootFinalizer(Exception __exception, LootContainer __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null || _lootLength == null) return __exception;
            var items = __instance.inventory?.itemList ?? new List<Item>();
            var pairs = string.Join(",", items.Select(i => "[" + i.uid.Value.ToString(CultureInfo.InvariantCulture) + "," + ((uint)i.info.itemid).ToString(CultureInfo.InvariantCulture) + "]"));
            End(Begin("loot", "ent", __instance.net.ID.Value).Bits("dt", (float)_lootLength.GetValue(__instance)).Append(",\"pairs\":[").Append(pairs).Append(']'));
            return __exception;
        }

        private static FieldInfo _timerOwner;

        /// dung: a LivestockAnimal's dung timer (PersistentTimer id 4) started, its duration as "dt".
        private static void TimerPrefix(PersistentTimer __instance, float duration)
        {
            if (!RandTap.OnMain || __instance == null || __instance.Id != LivestockAnimal.DungTimerId || _timerOwner == null) return;
            if (!(_timerOwner.GetValue(__instance) is LivestockAnimal a) || a.net == null) return;
            End(Begin("dung", "ent", a.net.ID.Value).Bits("dt", duration));
        }

        /// terrain: each connected player whose time slice this frame is (AntiHack.ValidateAgainstTerrain,
        /// `frameCount % terrain_timeslice == netId % terrain_timeslice`), before its ShouldIgnore; "f" = frameCount.
        private static void TerrainPrefix()
        {
            var slice = ConVar.AntiHack.terrain_timeslice;
            if (!RandTap.OnMain || slice <= 0) return;
            var frame = Time.frameCount;
            foreach (var p in BasePlayer.activePlayerList)
            {
                if (p?.net == null || (int)(p.net.ID.Value % (ulong)slice) != frame % slice) continue;
                End(Begin("terrain", "user", (ulong)p.userID)
                    .Append(",\"ent\":").Append(p.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                    .Append(",\"f\":").Append(frame.ToString(CultureInfo.InvariantCulture)));
            }
        }

        /// car_damage: a GroundVehicle's DoCollisionDamage (physics-made amount), "other" = hitEntity.
        private static void CollisionPrefix(GroundVehicle __instance, BaseEntity hitEntity, float damage)
        {
            if (!RandTap.OnMain || __instance?.net == null || hitEntity?.net == null) return;
            End(Begin("car_damage", "ent", __instance.net.ID.Value).Bits("dt", damage)
                .Append(",\"other\":").Append(hitEntity.net.ID.Value.ToString(CultureInfo.InvariantCulture)));
        }

        /// heli_damage: BaseHelicopter.DelayedImpactDamage's `pendingImpactDamage` (ProcessCollision's
        /// physics-made sum, a fraction of MaxHealth), "max" = MaxHealth().
        private static void HeliImpactPrefix(BaseHelicopter __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null || _pendingImpact == null) return;
            End(Begin("heli_damage", "ent", __instance.net.ID.Value).Bits("dt", (float)_pendingImpact.GetValue(__instance))
                .Bits("max", __instance.MaxHealth()));
        }

        private static void SpoilPrefix(object __instance, Item foodItem)
        {
            if (!RandTap.OnMain || foodItem == null || _spoilLast == null) return;
            var last = (IDictionary)_spoilLast.GetValue(__instance);
            Job("spoil", foodItem.uid.Value, last != null && last.Contains(foodItem.uid) ? Since(last[foodItem.uid]) : 0f, null);
        }

        /// flags: 1 = TickNeeds' sleeping scale (night, sleeping or resting), 2 = grazing,
        /// 4 = from a trough, 8 = drinking.
        private static void NeedsPrefix(LivestockAnimal entity)
        {
            if (!RandTap.OnMain || entity == null || entity.IsDestroyed || entity.net == null || _needsTick == null) return;
            var flags = (IsNight() || entity.IsSleeping() || entity.IsResting() ? 1 : 0) | (entity.IsGrazing() ? 2 : 0)
                | (entity.IsGrazingFromTrough ? 4 : 0) | (entity.IsDrinking() ? 8 : 0);
            Job("needs", entity.net.ID.Value, Since(_needsTick.GetValue(entity)), flags);
        }

        private static void HappinessPrefix(FarmableAnimal entity)
        {
            if (!RandTap.OnMain || entity == null || entity.IsDestroyed || entity.net == null || _happyTick == null) return;
            Job("happiness", entity.net.ID.Value, Since(_happyTick.GetValue(entity)), null);
        }
    }
}
