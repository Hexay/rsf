using System;
using System.Collections.Generic;
using System.IO;
using HarmonyLib;
using Unity.Collections;
using UnityEngine;

namespace Rsf.AhTap
{
    /// <summary>
    /// Entry point; inert unless RSF_AHTAP=1. Records vanilla's movement-AntiHack inputs and
    /// verdicts to HarmonyMods/rsf-ahtap/ahtap.jsonl for the rsf-antihack oracle
    /// (docs/antihack/ANTIHACK.md). Patch points (build 25902425, BasePlayer.cs / AntiHack.cs):
    /// OnReceiveTick :15286 + UpdatePositionFromTick :15601 (per tick), ServerPreFinalize :15948
    /// (state and tick path before validation), AntiHack.ValidateMoves :743 (the cached state it
    /// reads), ServerFinalizePlayers :15964 (verdict, state after),
    /// AntiHack.AddViolation :1780, AntiHack.IsInsideTerrain :1005, BasePlayer.Kick :13100.
    /// Stops when the file named by RSF_AHTAP_STOP appears (then writes ahtap.done).
    /// </summary>
    public sealed class AhTapMod : IHarmonyModHooks
    {
        private const string HarmonyId = "dev.rsf.ahtap";
        private static Harmony _harmony;
        private static AhWriter _w;
        private static string _dir;
        private static string _stopFile;
        private static bool _started;
        private static float _nextPoll;
        private static readonly Dictionary<int, AhStates.Snapshot> Pre = new Dictionary<int, AhStates.Snapshot>();

        private static bool _reached;
        private static int _countBefore;
        private static Vector3 _endBefore;
        private static float _dtBefore;

        public void OnLoaded(OnHarmonyModLoadedArgs args)
        {
            if (Environment.GetEnvironmentVariable("RSF_AHTAP") != "1") return;
            try
            {
                // HarmonyLoader loads from a byte array, so Assembly.Location is empty; cwd is the server root.
                _dir = Path.Combine(Directory.GetCurrentDirectory(), "HarmonyMods", "rsf-ahtap");
                Directory.CreateDirectory(_dir);
                File.Delete(Path.Combine(_dir, "ahtap.done"));
                _stopFile = Environment.GetEnvironmentVariable("RSF_AHTAP_STOP");
                _w = new AhWriter(Path.Combine(_dir, "ahtap.jsonl"));
                _harmony = new Harmony(HarmonyId);
                var self = typeof(AhTapMod);
                var bp = typeof(BasePlayer);
                Patch(AccessTools.Method(typeof(ServerMgr), "Update"), null, nameof(UpdatePostfix));
                Patch(AccessTools.Method(bp, "OnReceiveTick"), nameof(ReceivePrefix), nameof(ReceivePostfix));
                Patch(AccessTools.Method(bp, "UpdatePositionFromTick"), nameof(UpdatePosPrefix), null);
                Patch(AccessTools.Method(bp, "ServerPreFinalize"), nameof(PreFinalizePrefix), null);
                Patch(AccessTools.Method(bp, "ServerFinalizePlayers"), nameof(FinalizePrefix), null);
                Patch(AccessTools.Method(typeof(AntiHack), "ValidateMoves"), nameof(ValidatePrefix), null);
                Patch(AccessTools.Method(typeof(AntiHack), nameof(AntiHack.AddViolation)), null, nameof(ViolationPostfix));
                Patch(AccessTools.Method(typeof(AntiHack), nameof(AntiHack.IsInsideTerrain)), null, nameof(TerrainPostfix));
                Patch(AccessTools.Method(bp, nameof(BasePlayer.Kick)), nameof(KickPrefix), null);
                Debug.Log("[rsf-ahtap] armed -> " + _dir);

                void Patch(System.Reflection.MethodInfo m, string prefix, string postfix)
                {
                    if (m == null) throw new MissingMethodException("patch target missing (prefix " + prefix + ", postfix " + postfix + ")");
                    _harmony.Patch(m, prefix == null ? null : new HarmonyMethod(self, prefix), postfix == null ? null : new HarmonyMethod(self, postfix));
                }
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] load failed: " + ex); }
        }

        public void OnUnloaded(OnHarmonyModUnloadedArgs args)
        {
            try
            {
                _harmony?.UnpatchAll(HarmonyId);
                _w?.Close();
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] unload failed: " + ex); }
        }

        private static void UpdatePostfix()
        {
            try
            {
                if (_w == null) return;
                if (!_started && Rust.Application.isServerStarted && !Rust.Application.isLoading)
                {
                    _started = true;
                    _w.Begin("hdr").Raw("convars", AhStates.ConvarsJson()).End();
                    Debug.Log("[rsf-ahtap] server started; recording");
                }
                if (Time.realtimeSinceStartup < _nextPoll) return;
                _nextPoll = Time.realtimeSinceStartup + 0.5f;
                _w.Flush();
                if (!string.IsNullOrEmpty(_stopFile) && File.Exists(_stopFile))
                {
                    _w.Close();
                    File.WriteAllText(Path.Combine(_dir, "ahtap.done"), _w.Lines.ToString());
                    Debug.Log($"[rsf-ahtap] done: {_w.Lines} lines");
                    _w = null;
                }
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] update failed: " + ex); }
        }

        private static void ReceivePrefix(BasePlayer __instance)
        {
            _reached = false;
            var i = __instance.ActivePlayerInd;
            if (i < 0) return;
            var cache = BasePlayer.PlayerStates.TickCache.ReadOnly;
            _countBefore = AhStates.SegmentCount(cache, i);
            _endBefore = TickInterpolatorCache.GetEndPoint(cache, i);
            _dtBefore = AhStates.Get(BasePlayer.PlayerStates.TickDeltaTime, i);
        }

        private static void UpdatePosPrefix() => _reached = true;

        private static void ReceivePostfix(BasePlayer __instance, PlayerTick msg, bool wasPlayerStalled)
        {
            try
            {
                var i = __instance.ActivePlayerInd;
                if (_w == null || i < 0 || msg == null) return;
                var count = AhStates.SegmentCount(BasePlayer.PlayerStates.TickCache.ReadOnly, i);
                var ms = __instance.modelState;
                var input = msg.inputState;
                _w.Begin("recv").Int("id", (long)__instance.net.ID.Value)
                    .Int("seq", input == null ? -1 : (long)input.mouseDelta.z)
                    .Vec("pos", msg.position).Vec("eye", msg.eyePos)
                    .Int("ms", ms?.flags ?? -1).Bits("duck", ms?.ducking ?? 0f)
                    .Int("btn", input?.buttons ?? 0).Int("par", (long)msg.parentID.Value)
                    .Int("stall", wasPlayerStalled ? 1 : 0).Int("reach", _reached ? 1 : 0)
                    .Int("add", count > _countBefore ? 1 : 0).Vec("end", _endBefore).Bits("dt", _dtBefore)
                    .Int("sleep", __instance.IsSleeping() ? 1 : 0).Int("dead", __instance.IsDead() ? 1 : 0)
                    .Floats("ps", AntiHack.PlayerStates[i].TickDistancePausetime, AntiHack.PlayerFlyhackStates[i].LastInAirTime, AntiHack.PlayerFlyhackStates[i].IsInAir ? 1f : 0f)
                    .End();
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] recv failed: " + ex); }
        }

        private static void PreFinalizePrefix(NativeArray<int>.ReadOnly indices)
        {
            try
            {
                Pre.Clear();
                foreach (var i in indices)
                {
                    var s = AhStates.Take(i);
                    s.Pts = AhStates.Path(i);
                    Pre[i] = s;
                }
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] prefinalize failed: " + ex); }
        }

        /// The position-dependent cached state the checks read; ServerFinalizePlayers sees it
        /// re-cached at the new position (BasePlayer.cs:15763).
        private static void ValidatePrefix(NativeArray<int>.ReadOnly indices)
        {
            try
            {
                foreach (var i in indices)
                {
                    if (!Pre.TryGetValue(i, out var s)) continue;
                    var c = BasePlayer.PlayerStates.CachedStates[i];
                    s.Vs = new[] { c.IsSwimming ? 1f : 0f, c.IsOnLadder ? 1f : 0f, c.WaterFactor };
                }
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] validate failed: " + ex); }
        }

        private static void FinalizePrefix(NativeArray<BasePlayer.PositionChange>.ReadOnly posChanges, NativeArray<int>.ReadOnly finalizeIndices)
        {
            try
            {
                if (_w == null) return;
                var st = BasePlayer.PlayerStates;
                foreach (var i in finalizeIndices)
                {
                    var p = ByIndex(i);
                    if (p == null) continue;
                    var c = st.CachedStates[i];
                    _w.Begin("fin").Int("id", (long)p.net.ID.Value).Bits("dt", st.TickDeltaTime[i]).Int("chg", (int)posChanges[i]);
                    Pre.TryGetValue(i, out var pre);
                    _w.BeginList("pts");
                    foreach (var pt in pre?.Pts ?? AhStates.Path(i)) _w.Item(pt);
                    _w.EndList();
                    _w.Vec("lp", st.PlayerLocalPos[i]).Vec("tp", p.transform.position)
                        .Int("ms", (int)st.PlayerModelStateFlags[i]).Bits("duck", st.PlayerModelStateDucking[i])
                        .Int("swim", c.IsSwimming ? 1 : 0).Int("lad", c.IsOnLadder ? 1 : 0).Int("pf", (long)c.PlayerFlags)
                        .Floats("cs", c.WaterFactor, c.ClothingMoveSpeedReduction, c.ClothingWaterSpeedBonus, c.WeaponMoveSpeedScale, c.ModifiersMovementMultiplier, c.MovementModify.drag)
                        .Int("rtc", (long)p.rawTickCount).Int("mnt", p.isMounted ? 1 : 0).Int("parent", p.HasParent() ? 1 : 0);
                    if (pre != null) AhStates.Write(_w, "pre_", pre);
                    if (pre?.Vs != null) _w.Floats("vs", pre.Vs);
                    AhStates.Write(_w, "", AhStates.Take(i));
                    _w.End();
                }
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] finalize failed: " + ex); }
        }

        // StableObjectArray.Objects is a ReadOnlySpan, which the netstandard reference can't bind to the game's mscorlib.
        private static BasePlayer ByIndex(int i)
        {
            foreach (var p in BasePlayer.activePlayerList)
                if (p != null && p.ActivePlayerInd == i) return p;
            return null;
        }

        private static void ViolationPostfix(BasePlayer ply, AntiHackType type, float amount, GameObject gameObject)
        {
            try
            {
                if (_w == null || ply == null || ply.ActivePlayerInd < 0) return;
                _w.Begin("vio").Int("id", (long)ply.net.ID.Value).Int("type", (int)type).Bits("amt", amount)
                    .Bits("lvl", AntiHack.PlayerStates[ply.ActivePlayerInd].ViolationLevel)
                    .Str("col", gameObject == null ? "" : gameObject.name).Vec("tp", ply.transform.position).End();
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] violation failed: " + ex); }
        }

        private static void TerrainPostfix(BasePlayer ply, bool __result)
        {
            try
            {
                if (_w == null || ply == null) return;
                _w.Begin("ter").Int("id", (long)ply.net.ID.Value).Vec("pos", ply.transform.position).Int("in", __result ? 1 : 0).End();
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] terrain failed: " + ex); }
        }

        private static void KickPrefix(BasePlayer __instance, string reason)
        {
            try
            {
                if (_w == null || __instance?.net == null) return;
                _w.Begin("kick").Int("id", (long)__instance.net.ID.Value).Str("reason", reason).End();
                _w.Flush();
            }
            catch (Exception ex) { Debug.LogError("[rsf-ahtap] kick failed: " + ex); }
        }
    }
}
