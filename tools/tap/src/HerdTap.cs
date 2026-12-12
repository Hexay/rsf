using System;
using System.Globalization;
using HarmonyLib;
using Rust.Ai.Gen2;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// The livestock AI's decisions no client sees, as they happen, into rand.jsonl (ClockTap's
    /// format; consumed by tools/replay clock_ticks.rs → rsf_server::livestock, replays only):
    /// herd_state: a LivestockAnimal's FSM entering a state ("state", its pose "pos"/"rot" then);
    /// herd_flag: one of its FSM flag setters changing its flag ("bit", "on");
    /// overgraze: an OvergrazedArea.MarkOvergrazed spawn ("pos"); depleted_kill: DepletedArea.KillMe;
    /// herd_pose: a LivestockAnimal's save cache built (GetSaveCache), with the pose it saves;
    /// herd_familiar: OnPlayerSensed's AddFamiliarity ("other" = the player, "dt" = the seconds).
    /// </summary>
    internal static class HerdTap
    {
        public static void Arm(Harmony harmony)
        {
            var patched = 0;
            void Patch(Type type, string method, string prefix, string postfix = null, string finalizer = null)
            {
                var m = AccessTools.Method(type, method);
                if (m == null) { Debug.LogWarning($"[rsf-tap] herd site missing: {type.Name}.{method}"); return; }
                harmony.Patch(m, prefix: prefix == null ? null : new HarmonyMethod(typeof(HerdTap), prefix),
                    postfix: postfix == null ? null : new HarmonyMethod(typeof(HerdTap), postfix),
                    finalizer: finalizer == null ? null : new HarmonyMethod(typeof(HerdTap), finalizer));
                patched++;
            }
            Patch(typeof(FSMComponent), "SetState", nameof(StatePrefix), nameof(StatePostfix));
            Patch(typeof(LivestockAnimal), "SetGrazing", nameof(GrazingPrefix));
            Patch(typeof(LivestockAnimal), "SetDrinking", nameof(DrinkingPrefix));
            Patch(typeof(LivestockAnimal), "SetSleeping", nameof(SleepingPrefix));
            Patch(typeof(LivestockAnimal), "SetMating", nameof(MatingPrefix));
            Patch(typeof(LivestockAnimal), "SetResting", nameof(RestingPrefix));
            Patch(typeof(LivestockAnimal), "SetFrisky", nameof(FriskyPrefix));
            Patch(typeof(LivestockAnimal), "SetLyingIn", nameof(LyingInPrefix));
            Patch(typeof(OvergrazedArea), "MarkOvergrazed", null, null, nameof(OvergrazeFinalizer));
            Patch(typeof(DepletedArea), "KillMe", nameof(KillPrefix));
            Patch(typeof(BaseNetworkable), "GetSaveCache", nameof(CachePrefix), nameof(CachePostfix));
            Patch(typeof(LivestockAnimal), "OnPlayerSensed", nameof(SensedPrefix), null, nameof(SensedFinalizer));
            Patch(typeof(LivestockAnimal), "AddFamiliarity", nameof(FamiliarityPrefix));
            Patch(typeof(LivestockAnimalFSM.State_ShovingAttack), "DoDamage", nameof(BlowPrefix));
            Patch(typeof(State_AttackWithTracking), "DoDamage", nameof(BlowPrefix));
            Debug.Log($"[rsf-tap] herd: {patched} methods patched");
        }

        private static void StatePrefix(out UnityEngine.Random.State __state) => __state = UnityEngine.Random.state;

        // herd_blow: a livestock attack's DoDamage about to run: the senses' Target ("other", 0 = none) and its
        // server pose then, the input ours' ported DoDamage tests a puppet victim's reach with (livestock/kick.rs)
        private static void BlowPrefix(FSMStateBase __instance)
        {
            if (!RandTap.OnMain || !(__instance.Owner is LivestockAnimal a) || a.net == null) return;
            var senses = a.GetComponent<SenseComponent>();
            var tgt = senses == null ? null : SenseTarget(senses);
            var sb = ClockTap.Begin("herd_blow", "ent", a.net.ID.Value)
                .Append(",\"other\":").Append((tgt != null && tgt.net != null ? tgt.net.ID.Value : 0UL).ToString(CultureInfo.InvariantCulture));
            if (tgt != null) sb.Vec("pos", tgt.transform.position).Vec("rot", tgt.transform.rotation.eulerAngles);
            RandTap.Write(sb.Append("}").ToString());
        }

        private static void StatePostfix(FSMComponent __instance, UnityEngine.Random.State __state)
        {
            if (RandTap.OnMain && __instance.CurrentState?.Owner is BaseNPC2 npc && !(npc is LivestockAnimal) && npc.net != null)
            {
                Gen2State(__instance, npc, __state);
                return;
            }
            if (!RandTap.OnMain || !(__instance.CurrentState?.Owner is LivestockAnimal a) || a.net == null) return;
            var t = a.transform;
            // "s0"/"target" as gen2_state's: a mid-life livestock restore re-enters from them
            var sb = ClockTap.Begin("herd_state", "ent", a.net.ID.Value).Vec("pos", t.position).Vec("rot", t.rotation.eulerAngles);
            var agent = a.GetComponent<RustNavMeshAgent>();
            if (agent != null && agent.hasPath) sb.Vec("target", agent.destinationWS);
            var line = sb.Append(",\"s0\":").Append(RandTap.Ints(__state))
                .Append(",\"state\":\"").Append(__instance.CurrentState.Name).Append("\"}").ToString();
            HerdLast[a.net.ID.Value] = line;
            LastAt[a.net.ID.Value] = Time.time;
            RandTap.Write(line);
        }

        // Each livestock animal's last herd_state, written again at every rsf.mark as "herd_last"
        // (a herd_state there would replay as a fresh entry), with its herd_mind snapshot.
        private static readonly System.Collections.Generic.Dictionary<ulong, string> HerdLast = new System.Collections.Generic.Dictionary<ulong, string>();

        private const string HerdStateClock = "\"clock\":\"herd_state\"";

        // gen2_state: a Gen2 animal entering a state, its pose and the Random state before the entry
        // ("s0": ours re-enters it from there at a window's start, rsf_server animal::brain::restore).
        private static void Gen2State(FSMComponent fsm, BaseNPC2 npc, UnityEngine.Random.State before)
        {
            var t = npc.transform;
            var sb = ClockTap.Begin("gen2_state", "ent", npc.net.ID.Value).Vec("pos", t.position).Vec("rot", t.rotation.eulerAngles);
            // "target": the agent's destination once the state entered (a roam's pick)
            var agent = npc.GetComponent<RustNavMeshAgent>();
            if (agent != null && agent.hasPath) sb.Vec("target", agent.destinationWS);
            // "speed"/"damp": the agent's currentSpeed and its SmoothDamp velocity (a restore warps from rest otherwise)
            if (agent != null) sb.Bits("speed", AgentSpeed(agent)).Bits("damp", AgentDamp(agent));
            // "home": the roam's home, set at the animal's first roam ever (before most windows)
            if (RoamOf(fsm) is State_Roam roam && RoamHome(roam) is Vector3 home) sb.Vec("home", home);
            // "other": the senses' target then (a restored Flee/Chase needs it)
            var senses = npc.GetComponent<SenseComponent>();
            if (senses != null && SenseTarget(senses) is BaseEntity tgt && tgt.net != null)
                sb.Append(",\"other\":").Append(tgt.net.ID.Value.ToString(CultureInfo.InvariantCulture));
            var line = sb.Append(",\"s0\":").Append(RandTap.Ints(before))
                .Append(",\"state\":\"").Append(fsm.CurrentState.Name).Append("\"}").ToString();
            Gen2Last[npc.net.ID.Value] = line;
            LastAt[npc.net.ID.Value] = Time.time;
            RandTap.Write(line);
        }

        private static readonly AccessTools.FieldRef<RustNavMeshAgent, float> AgentSpeed = AccessTools.FieldRefAccess<RustNavMeshAgent, float>("currentSpeed");
        private static readonly AccessTools.FieldRef<RustNavMeshAgent, float> AgentDamp = AccessTools.FieldRefAccess<RustNavMeshAgent, float>("dampVelocity");
        private static readonly AccessTools.FieldRef<SenseComponent, BaseEntity> SenseTarget = AccessTools.FieldRefAccess<SenseComponent, BaseEntity>("Target");
        private static readonly AccessTools.FieldRef<State_Roam, Vector3?> RoamHome = AccessTools.FieldRefAccess<State_Roam, Vector3?>("spawnPosition");

        // The FSM's public `roam` field (BasicAnimalFsm, CritterAnimalFSM, Wolf2FSM, TigerFSM, CrocodileFSM).
        private static readonly System.Collections.Generic.Dictionary<Type, System.Reflection.FieldInfo> RoamFields = new System.Collections.Generic.Dictionary<Type, System.Reflection.FieldInfo>();

        private static State_Roam RoamOf(FSMComponent fsm)
        {
            var t = fsm.GetType();
            if (!RoamFields.TryGetValue(t, out var f))
            {
                f = AccessTools.Field(t, "roam");
                RoamFields[t] = f != null && typeof(State_Roam).IsAssignableFrom(f.FieldType) ? f : null;
                f = RoamFields[t];
            }
            return f?.GetValue(fsm) as State_Roam;
        }

        // Each live animal's last entry, written again at every rsf.mark: a window's slice starts at
        // its save, long after most animals entered their state (wild Gen2 animals are not saved).
        private static readonly System.Collections.Generic.Dictionary<ulong, string> Gen2Last = new System.Collections.Generic.Dictionary<ulong, string>();

        // Each animal's last entry's Time.time (Gen2Last's and HerdLast's): a start mark's pre-roll reaches the oldest live one.
        private static readonly System.Collections.Generic.Dictionary<ulong, float> LastAt = new System.Collections.Generic.Dictionary<ulong, float>();

        public static void Mark(string label)
        {
            if (!RandTap.OnMain) return;
            if (label.StartsWith("start", StringComparison.Ordinal))
            {
                var since = float.MaxValue;
                foreach (var kv in LastAt)
                    if (kv.Value < since && BaseNetworkable.serverEntities.Find(new NetworkableId(kv.Key)) is BaseNPC2 n && n.IsValid()) since = kv.Value;
                if (since < float.MaxValue) SaveClockTap.PreRoll(since);
            }
            foreach (var kv in Gen2Last)
                if (BaseNetworkable.serverEntities.Find(new NetworkableId(kv.Key)) is BaseNPC2 npc && npc.IsValid())
                    RandTap.Write(Gen2PhaseTap.With(WithSense(kv.Value, npc.GetComponent<SenseComponent>()), npc));
            foreach (var kv in HerdLast)
            {
                if (!(BaseNetworkable.serverEntities.Find(new NetworkableId(kv.Key)) is LivestockAnimal a) || !a.IsValid()) continue;
                var last = kv.Value.Replace(HerdStateClock, "\"clock\":\"herd_last\"");
                RandTap.Write(Gen2PhaseTap.With(WithSense(last, a.GetComponent<SenseComponent>()), a));
                if (a.GetComponent<LivestockAnimalFSM>() is LivestockAnimalFSM fsm) RandTap.Write(HerdMindTap.Line(a, fsm));
            }
        }

        // "sense": the senses' tick phase at the mark (nextRefreshTime, LastTickTime as f64 bits):
        // a restored brain's first sense tick lands where vanilla's next one did.
        // "mark_target": [Target's net id (0 = none), lastTargetTime f64 bits] at the mark: a sense
        // tick after the state's entry may have set or cleared it ("other" is the entry's).
        private static string WithSense(string line, SenseComponent s)
        {
            if (s == null) return line;
            double? last = SenseLast(s);
            string Bits(double d) => ((ulong)BitConverter.DoubleToInt64Bits(d)).ToString(CultureInfo.InvariantCulture);
            var tgt = SenseTarget(s);
            var id = tgt != null && tgt.net != null ? tgt.net.ID.Value : 0UL;
            return line.Substring(0, line.Length - 1) + ",\"sense\":[" + Bits(SenseNext(s)) + "," + Bits(last ?? SenseNext(s)) + "]"
                + ",\"mark_target\":[" + id.ToString(CultureInfo.InvariantCulture) + "," + Bits(SenseTargetTime(s) ?? 0) + "]}";
        }

        private static readonly AccessTools.FieldRef<SenseComponent, double?> SenseTargetTime = AccessTools.FieldRefAccess<SenseComponent, double?>("lastTargetTime");

        private static readonly AccessTools.FieldRef<SenseComponent, double> SenseNext = AccessTools.FieldRefAccess<SenseComponent, double>("nextRefreshTime");
        private static readonly AccessTools.FieldRef<SenseComponent, double?> SenseLast = AccessTools.FieldRefAccess<SenseComponent, double?>("_lastTickTime");

        // Only calls that change the flag: the setters run every FSM tick with the same value.
        private static void Flag(LivestockAnimal a, BaseEntity.Flags flag, bool on)
        {
            if (!RandTap.OnMain || a?.net == null || a.HasFlag(flag) == on) return;
            ClockTap.End(ClockTap.Begin("herd_flag", "ent", a.net.ID.Value)
                .Append(",\"bit\":").Append(((int)flag).ToString(CultureInfo.InvariantCulture))
                .Append(",\"on\":").Append(on ? "true" : "false"));
        }

        private static void GrazingPrefix(LivestockAnimal __instance, bool grazing) => Flag(__instance, BaseEntity.Flags.Reserved8, grazing);
        private static void DrinkingPrefix(LivestockAnimal __instance, bool drinking) => Flag(__instance, BaseEntity.Flags.Reserved13, drinking);
        private static void SleepingPrefix(LivestockAnimal __instance, bool sleeping) => Flag(__instance, BaseEntity.Flags.Reserved11, sleeping);
        private static void MatingPrefix(LivestockAnimal __instance, bool mating) => Flag(__instance, BaseEntity.Flags.Reserved12, mating);
        private static void RestingPrefix(LivestockAnimal __instance, bool resting) => Flag(__instance, BaseEntity.Flags.Reserved14, resting);
        private static void FriskyPrefix(LivestockAnimal __instance, bool frisky) => Flag(__instance, BaseEntity.Flags.Reserved15, frisky);
        private static void LyingInPrefix(LivestockAnimal __instance, bool lyingIn) => Flag(__instance, BaseEntity.Flags.Reserved17, lyingIn);

        private static Exception OvergrazeFinalizer(Exception __exception, OvergrazedArea __result)
        {
            if (!RandTap.OnMain || __result == null || __result.net == null) return __exception;
            ClockTap.End(ClockTap.Begin("overgraze", "ent", __result.net.ID.Value).Vec("pos", __result.transform.position));
            return __exception;
        }

        private static readonly AccessTools.FieldRef<BaseNetworkable, System.IO.MemoryStream> SaveCache =
            AccessTools.FieldRefAccess<BaseNetworkable, System.IO.MemoryStream>("_SaveCache");

        private static void CachePrefix(BaseNetworkable __instance, out bool __state) =>
            __state = __instance is LivestockAnimal && SaveCache(__instance) == null;

        // The pose BaseEntity.Save(forDisk) writes into the cache it builds.
        private static void CachePostfix(BaseNetworkable __instance, bool __state)
        {
            if (!__state || !RandTap.OnMain || __instance.net == null) return;
            var t = __instance.transform;
            ClockTap.End(ClockTap.Begin("herd_pose", "ent", __instance.net.ID.Value).Vec("pos", t.localPosition).Vec("rot", t.localRotation.eulerAngles));
        }

        private static bool sensing;

        private static void SensedPrefix() => sensing = true;

        private static Exception SensedFinalizer(Exception __exception)
        {
            sensing = false;
            return __exception;
        }

        // Only the senses' credit (OnPlayerSensed): the animal's pose between FSM states and the
        // sense ticks' dt are vanilla's alone.
        private static void FamiliarityPrefix(LivestockAnimal __instance, ulong userId, float seconds)
        {
            if (!sensing || !RandTap.OnMain || __instance?.net == null) return;
            ClockTap.End(ClockTap.Begin("herd_familiar", "ent", __instance.net.ID.Value)
                .Append(",\"other\":").Append(userId.ToString(CultureInfo.InvariantCulture)).Bits("dt", seconds));
        }

        private static void KillPrefix(DepletedArea __instance)
        {
            if (!RandTap.OnMain || __instance?.net == null) return;
            ClockTap.End(ClockTap.Begin("depleted_kill", "ent", __instance.net.ID.Value));
        }
    }
}
