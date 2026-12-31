using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading;
using HarmonyLib;
using UnityEngine;
using Debug = UnityEngine.Debug;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// Vanilla's UnityEngine.Random state around each call of a curated method, to rand.jsonl beside
    /// tap.jsonl: {"t","site","depth","s0":[4],"s1":[4]} per call that drew (s0 != s1), plus one
    /// {"cal":…} block of seeded outputs that pins Unity's native formulas. Random's draws are
    /// InternalCalls Harmony can't patch, so states are read around the consumers instead; the
    /// replay re-runs Unity's xorshift128 from s0 (rsf_server::rand). See docs/net/TAP.md.
    /// </summary>
    internal static class RandTap
    {
        /// The vanilla methods whose draws rsf-server ports (`rand::` site names). Missing ones are
        /// logged and skipped, so the list survives a build that renames one.
        private static readonly string[] Sites =
        {
            "AimConeUtil.GetModifiedAimConeDirection", "BaseLauncher.SV_Launch",
            "ItemModCookable.CycleCooking", "BaseOven.ConsumeFuel", "KeyLock.OnDeployed",
            "ItemModContainerArmorSlot.GetRandomSlotCount",
            "GrowableGenes.GenerateRandom", "PlayerBelt.DropActive",
            "PlayerInventory.GetDropVelocity", "BasePlayer.GetDropVelocity",
            "BasePlayer.GoToCrawling", "BasePlayer.GoToIncapacitated", "BasePlayer.StartWoundedTick", "BasePlayer.WoundingTick",
            "BasePlayer.RecoverFromWounded", "BasePlayer.CreateWorldProjectile",
            "ResourceDispenser.GiveResources", "ResourceDispenser.GiveResourceFromItem",
            "ResourceDispenser.DoGather", "OreResourceEntity.SpawnBonusSpot", "TreeEntity.ServerInit",
            "TreeEntity.SpawnNewHotspotMarker", "TreeMarkerData.GetNearbyPoint", "ItemModConsume.DoAction",
            "LootContainer.SpawnLoot", "LootContainer.PopulateLoot", "LootSpawn.SpawnIntoContainer",
            "DropUtil.DropItems", "RandomItemDispenser.DistributeItems", "DudTimedExplosive.Explode",
            "DudTimedExplosive.RPC_Pickup", "TimedExplosive.GetRandomTimerTime",
            "DudTimedExplosive.GetRandomTimerTime", "ThrownWeapon.DoThrowImpl", "ServerMgr.FindSpawnPoint", "DeepSeaManager.GetDeepSeaExitPosition", "DecayEntity.OnDied",
            "DecayEntity.SpawnDebris", "FireBall.ServerInit", "FireBall.TryToSpread", "FireBall.Think",
            "ItemModProjectile.ServerProjectileHit", "ItemModProjectileSpawn.ServerProjectileHit",
            "EffectDictionary.LookupEffect",
            "BallistaGun.ServerInit", "AutoTurret.ServerInit", "BallistaGun.OnPlayerMounted", "Mortar.GetRandomFireOffset",
            "Mortar.ApplyServerPitchRecoil", "ItemContainer.RemoveFractionOfContainer",
            "BaseCorpse.SetupRigidBody", "EngineStorage.OnModuleDamaged", "ModularCar.PropagateDamageToModules",
            "MotorRowboat.ServerInit", "ModularCar.SpawnPreassignedModules", "TelephoneManager.GetUnusedTelephoneNumber",
            "State_Roam.TrySetRoamDestination", "Trans_RandomChance.OnStateEnter",
            "Trans_ElapsedTimeRandomized.OnStateEnter", "State_AnimalMontageLoop.OnStateEnter",
            "State_AnimalMontageLoop.OnStateUpdate",
            "State_PlayRandomAnimation.OnStateEnter",
            "State_Circle.OnStateEnter", "State_Attack.OnStateEnter", "State_PlayAnimLoop.OnStateEnter",
            // Owner.Invoke callbacks (and OnStateEnter's direct calls): entry pins never see them
            "State_CircleDynamic.UpdateAngle", "State_CircleDynamic.UpdateBurst", "State_CircleDynamic.EndBurst",
            "State_CircleDynamic.OnStateEnter", "State_Bark.OnStateEnter",
            "State_CrocCharge.Surprise", "State_CrocCharge.ResetSurprise",
            "ClawMarkSpawner.SpawnClawMarks", "Chicken.CheckEggDrop",
            // a scientist's flashlight or lasersight
            "ScientistNPC.EquipWeapon",
            // the NPC shot's spread and miss draws (sja/npcshots entries, too)
            "NpcShootingComponent.CalculateSpreadOffset", "NpcShootingComponent.CheckIfShouldMiss",
            "Rust.Ai.Gen2.LivestockAnimalFSM+State_ConsumeAtLocation.OnStateUpdate",
            "Rust.Ai.Gen2.LivestockAnimalFSM+State_Frolic.StartStretch",
            "Rust.Ai.Gen2.LivestockAnimalFSM+State_FriskyCanter.GetMoveDestination",
            "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_IsVeryHappy.EvaluateInternal",
            "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsBedtimeRest.EvaluateInternal",
            "Rust.Ai.Gen2.LivestockAnimalFSM+State_Rest.OnStateEnter",
            "Rust.Ai.Gen2.LivestockAnimalFSM+Trans_WantsRest.RollBedtimeRest",
            // LivestockAnimal.ServerInit's draws, in its order (research/ai/livestock.md § Open)
            "Rust.Ai.Gen2.LivestockAnimal.ServerInit", "Rust.Ai.Gen2.LivestockGenome.RollAllele",
            "Rust.Ai.Gen2.LivestockGenome.RollMarker", "Rust.Ai.Gen2.LivestockAnimal.TryGrantSpecial",
            "Rust.Ai.Gen2.LivestockAnimal.PickSpecial", "Rust.Ai.Gen2.LivestockAnimal.ApplyGenes",
            "Rust.Ai.Gen2.LivestockAnimal.RollAnimalName", "Rust.Ai.Gen2.LivestockLocaleWeights.PickFrom",
            "Rust.Ai.Gen2.LivestockAnimal.DrawFrom", "Rust.Ai.Gen2.LivestockAnimal.StartAgeTimer",
            "Rust.Ai.Gen2.LivestockAnimal.StartDungTimer", "Rust.Ai.Gen2.LivestockAnimal.InitSleep",
            "Rust.Ai.Gen2.LivestockAnimal.InitFamiliarity",
            "Rust.Ai.Gen2.JellyfishFSM+State_Drift.OnStateEnter",
            "Rust.Ai.Gen2.SwimmingNPCFSM+State_RoamWater.TryPickDestination",
            "RustNavMeshAgent.SampleConnectedPositions", "SenseComponent.Hurt", "State_Dead.StartRagdoll",
            "EggHuntEvent.SpawnEggs", "EggHuntEvent.GetRandomSpawnPoint", "EggHuntEvent.SpawnEggAtPoint",
            "EggHuntEvent.OnEggCollected", "CollectableEasterEgg.ServerInit",
            "FogMachine.UpdateMotionMode",
            "Recycler.RecycleThink", "ItemModWorkbenchRecycleBin.GetBonusItems", "ItemModWorkbenchEfficiency.GetBonusItems",
            // the prototype upgrade's bypass roll
            "Workbench.RPC_TechTreeUnlock",
            "ItemModSwap.PickRandomChoice", "ItemModSwap.PickWeightedRandomChoice",
            // LoadFish's and GetFish's draws are inside the cast's (Harmony can't patch GetFish)
            "BaseFishingRod.Server_RequestCast", "BaseFishingRod.CatchProcessBudgeted",
            // a rod's creation: LoadFish's shuffle seed
            "ItemModBaitContainer.SetAllowedItems",
            "BuoyancyPoint.Start", "Buoyancy.BuoyancyFixedUpdateBatched",
            // its TimeCachedValue refreshes (speed limit, drag): the generic Get can't be a site
            "PlayerBoat.VehicleFixedUpdate",
            "SlotMachine.RandomSpinResult", "Chainsaw.Server_StartEngine",
        };

        private static readonly FieldInfo[] StateFields =
            new[] { "s0", "s1", "s2", "s3" }.Select(n => AccessTools.Field(typeof(Random.State), n)).ToArray();

        private static readonly object Gate = new object();
        private static StreamWriter _out;
        private static int _mainThread;
        private static int _depth;
        private static long _calls, _records, _ticks;

        public static void Arm(Harmony harmony, string dir)
        {
            _mainThread = Thread.CurrentThread.ManagedThreadId;
            _out = new StreamWriter(new FileStream(Path.Combine(dir, "rand.jsonl"), FileMode.Create, FileAccess.Write, FileShare.Read), new UTF8Encoding(false), 1 << 16);
            var prefix = new HarmonyMethod(typeof(RandTap), nameof(Prefix));
            var finalizer = new HarmonyMethod(typeof(RandTap), nameof(Finalizer));
            var patched = 0;
            // RSF_TAP_RAND_SITES: extra comma-separated sites (fresh-boot pins: EquipLoadout, StartHealth); `*` adds RandTapAll's
            var extra = (Environment.GetEnvironmentVariable("RSF_TAP_RAND_SITES") ?? "").Split(new[] { ',' }, StringSplitOptions.RemoveEmptyEntries);
            var done = new HashSet<MethodBase>();
            foreach (var site in Sites.Concat(extra.Where(s => s != RandTapAll.Wildcard)).Distinct())
            {
                // a nested type is named by its full name (`Ns.Outer+Inner.Method`)
                var dot = site.LastIndexOf('.');
                var type = AccessTools.TypeByName(site.Substring(0, dot));
                var methods = type == null ? new List<MethodInfo>()
                    : AccessTools.GetDeclaredMethods(type).Where(m => m.Name == site.Substring(dot + 1) && !m.IsAbstract && !m.IsGenericMethodDefinition).ToList();
                if (methods.Count == 0) Debug.LogWarning("[rsf-tap] rand site missing: " + site);
                foreach (var m in methods)
                {
                    try { harmony.Patch(m, prefix: prefix, finalizer: finalizer); patched++; done.Add(m); }
                    catch (Exception ex) { Debug.LogWarning($"[rsf-tap] rand site {site} not patched: {ex.Message}"); }
                }
            }
            Debug.Log($"[rsf-tap] rand: {patched} methods patched");
            if (extra.Contains(RandTapAll.Wildcard)) RandTapAll.Arm(harmony, prefix, finalizer, done);
            AimTickTap.Arm(harmony);
            ClockTap.Arm(harmony);
            SaveClockTap.Arm(harmony);
            BodyTap.Arm(harmony);
            JitterTap.Arm(harmony);
            ShuffleTap.Arm(harmony);
        }

        internal static int Depth => _depth;

        private static void Prefix(out Random.State __state)
        {
            __state = default;
            if (Thread.CurrentThread.ManagedThreadId != _mainThread) return;
            var t0 = Stopwatch.GetTimestamp();
            __state = Random.state;
            _depth++;
            _ticks += Stopwatch.GetTimestamp() - t0;
        }

        // rsf-server's site names: `Outer+Inner` for a nested type (rsf-ai's ported sites)
        private static string SiteType(Type t) =>
            t?.DeclaringType != null ? t.DeclaringType.Name + "+" + t.Name : t?.Name;

        // A Gen2 AI draw's animal ("ent": rsf-server keys these calls per brain, draws.rs).
        private static ulong Gen2Owner(object instance)
        {
            BaseEntity e = instance switch
            {
                Rust.Ai.Gen2.FSMStateBase s => s.Owner,
                Rust.Ai.Gen2.FSMTransitionBase t => t.Owner,
                EntityComponent<BaseEntity> c => c.GetComponent<BaseEntity>(),
                BaseEntity b => b,
                _ => null,
            };
            return e?.net?.ID.Value ?? 0;
        }

        // The call's tag ("ent"): a Gen2 AI's animal, a scientist, a BuoyancyPoint's entity prefab (its net id differs in ours).
        private static ulong Owner(MethodBase method, object instance) =>
            method.DeclaringType?.Namespace == "Rust.Ai.Gen2" ? Gen2Owner(instance)
            : instance is BuoyancyPoint p ? p.GetComponentInParent<BaseEntity>()?.prefabID ?? 0
            : instance is ScientistNPC n ? n.net?.ID.Value ?? 0
            : 0;

        private static Exception Finalizer(Exception __exception, Random.State __state, MethodBase __originalMethod, object __instance)
        {
            if (Thread.CurrentThread.ManagedThreadId != _mainThread) return __exception;
            var t0 = Stopwatch.GetTimestamp();
            _depth--;
            _calls++;
            var s1 = Random.state;
            if (!s1.Equals(__state))
            {
                var site = SiteType(__originalMethod.DeclaringType) + "." + __originalMethod.Name;
                Write(new StringBuilder(160).Append("{\"t\":").Append(Now())
                    .Append(",\"site\":\"").Append(site).Append("\",\"depth\":").Append(_depth)
                    .Append(",\"s0\":").Append(Ints(__state)).Append(",\"s1\":").Append(Ints(s1))
                    .Append(Owner(__originalMethod, __instance) is var ent && ent != 0 ? ",\"ent\":" + ent.ToString(CultureInfo.InvariantCulture) : "")
                    .Append('}').ToString());
                _records++;
            }
            _ticks += Stopwatch.GetTimestamp() - t0;
            return __exception;
        }

        /// Seeded outputs of every Random API vanilla uses, then the state restored: the replay's
        /// port of Unity's native formulas is checked against these (rsf_server::rand tests).
        public static void Calibrate()
        {
            var saved = Random.state;
            var sb = new StringBuilder("{\"t\":").Append(Now()).Append(",\"cal\":[");
            void Entry(string op, params float[] v)
            {
                sb.Append("{\"op\":\"").Append(op).Append("\",\"v\":[")
                  .Append(string.Join(",", v.Select(f => BitConverter.SingleToInt32Bits(f).ToString(CultureInfo.InvariantCulture))))
                  .Append("],\"s\":").Append(Ints(Random.state)).Append("},");
            }
            Random.InitState(12345);
            Entry("init 12345");
            for (var i = 0; i < 6; i++) Entry("value", Random.value);
            for (var i = 0; i < 6; i++) Entry("range -1 1", Random.Range(-1f, 1f));
            for (var i = 0; i < 4; i++) Entry("range 2.5 3", Random.Range(2.5f, 3f));
            for (var i = 0; i < 6; i++) Entry("range_int 0 10", Random.Range(0, 10));
            for (var i = 0; i < 4; i++) Entry("range_int 1 100000", Random.Range(1, 100000));
            for (var i = 0; i < 3; i++) Entry("range_int 5 -5", Random.Range(5, -5));
            for (var i = 0; i < 6; i++) { var c = Random.insideUnitCircle; Entry("inside_unit_circle", c.x, c.y); }
            for (var i = 0; i < 4; i++) { var s = Random.insideUnitSphere; Entry("inside_unit_sphere", s.x, s.y, s.z); }
            for (var i = 0; i < 4; i++) { var s = Random.onUnitSphere; Entry("on_unit_sphere", s.x, s.y, s.z); }
            for (var i = 0; i < 2; i++) { var q = Random.rotation; Entry("rotation", q.x, q.y, q.z, q.w); }
            Random.InitState(-7);
            Entry("init -7");
            sb.Length--;
            Random.state = saved;
            Write(sb.Append("]}").ToString());
        }

        public static void Flush()
        {
            lock (Gate) _out?.Flush();
        }

        public static string Close()
        {
            lock (Gate)
            {
                _out?.Dispose();
                _out = null;
            }
            var ms = _ticks * 1000.0 / Stopwatch.Frequency;
            return $"{{\"calls\":{_calls},\"records\":{_records},\"ms\":{ms.ToString("F1", CultureInfo.InvariantCulture)}}}";
        }

        internal static bool OnMain => _out != null && Thread.CurrentThread.ManagedThreadId == _mainThread;

        internal static void Write(string line)
        {
            lock (Gate)
            {
                // A tap save's own records (save_loot, until, …) would read as the game's.
                if (_out == null || EntitySave.Saving) return;
                _out.Write(line);
                _out.Write('\n');
            }
        }

        internal static string Now() =>
            (DateTime.UtcNow - DateTime.UnixEpoch).TotalSeconds.ToString("F6", CultureInfo.InvariantCulture);

        /// Random.State's four ints, as unsigned (the generator's words).
        internal static string Ints(Random.State s)
        {
            object boxed = s;
            return "[" + string.Join(",", StateFields.Select(f => ((uint)(int)f.GetValue(boxed)).ToString(CultureInfo.InvariantCulture))) + "]";
        }
    }
}
