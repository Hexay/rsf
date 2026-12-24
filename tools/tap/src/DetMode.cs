using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_DETERMINISM=&lt;seed&gt;: vanilla on a frame clock. At load: Time.captureDeltaTime = RSF_DET_DT
    /// (default 1/32 s), wall-clock reads rewritten (DetClock), every work-queue budget unlimited.
    /// At server start: UnityEngine.Random and the static System.Randoms seeded. Each frame after
    /// start one det.jsonl line {"f","tt","dt","s","n"} (frame since start, Time.time and deltaTime
    /// bits, Random state, server entity count), "h" (order-free entity hash) every
    /// RSF_DET_HASH_EVERY frames. At frame RSF_DET_FRAMES: a blocking save copied to det-end.sav,
    /// det-done.json, and the tap closes (tap-run.sh stops the server). See research/determinism-spike.md.
    /// </summary>
    internal static class DetMode
    {
        private static StreamWriter _out;
        private static string _dir;
        private static int _startFrame = -1, _frames, _hashEvery, _fps;
        private static bool _done, _passive;

        public static bool Armed => _out != null;
        /// Armed and the start frame not reached yet (RSF_DET_NAVWAIT can hold it past server start).
        public static bool Waiting => _out != null && _startFrame < 0;

        /// Armed and driving DetClock (not RSF_DET_PASSIVE=1).
        public static bool Clocked => Armed && !_passive;

        public static void Arm(Harmony harmony, string dir)
        {
            var env = Environment.GetEnvironmentVariable("RSF_DETERMINISM");
            if (string.IsNullOrEmpty(env)) return;
            DetClock.Seed = int.Parse(env, CultureInfo.InvariantCulture);
            DetClock.Step = EnvDouble("RSF_DET_DT", 1.0 / 32);
            _frames = (int)EnvDouble("RSF_DET_FRAMES", 9600);
            _hashEvery = (int)EnvDouble("RSF_DET_HASH_EVERY", 32);
            _fps = (int)EnvDouble("RSF_DET_FPS", 0);
            _dir = dir;
            _passive = Environment.GetEnvironmentVariable("RSF_DET_PASSIVE") == "1";
            _out = new StreamWriter(Path.Combine(dir, "det.jsonl"), false, new UTF8Encoding(false), 1 << 16);
            _out.WriteLine($"{{\"loaded\":{Time.frameCount},\"tt\":{Bits(Time.time)},\"passive\":{(_passive ? "true" : "false")}}}");
            Debug.Log($"[rsf-det] armed seed {DetClock.Seed} dt {DetClock.Step} frames {_frames} passive {_passive}");
            if (_passive) return;
            Time.captureDeltaTime = (float)DetClock.Step;
            // Game time stays frozen until server start (StartServer restores the scale it found).
            Time.timeScale = 0f;
            Random.InitState(DetClock.Seed);
            _harmony = harmony;
            harmony.Patch(AccessTools.Method(typeof(Bootstrap), nameof(Bootstrap.StartServer)),
                prefix: new HarmonyMethod(typeof(DetMode), nameof(StartServerPrefix)));
        }

        private static Harmony _harmony;

        /// Patching JITs the callers, which runs their types' static initializers: before the
        /// command line and config are read, FileStorage would open the default identity's db.
        private static void StartServerPrefix()
        {
            if (_harmony == null) return;
            var h = _harmony;
            _harmony = null;
            // asset loading draws per frame, and its frame count follows the disk
            Random.InitState(DetClock.Seed);
            if (!Off("clock")) DetClock.Arm(h);
            if (!Off("queues")) WorkQueues.Arm(h);
            RandCensus.Arm(h, _dir);
            FillTap.Arm(h, _dir);
            InvokeLog.Arm(h, _dir);
            InvokeRegLog.Arm(h, _dir);
            HeliRotTap.Arm(h);
            FireBallTap.Arm(h);
            LiftTap.Arm(h, _dir);
            InvokeOrder.Arm(h);
            SpawnOrder.Arm(h);
            RandIsolate.Arm(h);
            StackProbe.Arm(h, _dir);
            SpawnLog.Arm(h, _dir);
            InputLock.Arm(h, _dir);
            if (!Off("nav")) DetNav.Arm(h);
        }

        /// RSF_DET_OFF=&lt;comma list&gt; (clock, queues, nav, hash): cost bisection only, outputs not deterministic.
        private static readonly string[] OffList = (Environment.GetEnvironmentVariable("RSF_DET_OFF") ?? "").Split(',');
        internal static bool Off(string part) => Array.IndexOf(OffList, part) >= 0;

        /// ServerMgr.Update's postfix, every frame.
        public static void Frame()
        {
            if (_out == null || _done) return;
            if (_startFrame < 0)
            {
                if (!Rust.Application.isServerStarted || Rust.Application.isLoading || (!_passive && NavBuilding())) return;
                _startFrame = Time.frameCount;
                if (_fps > 0) Application.targetFrameRate = _fps;
                if (!_passive)
                {
                    DetNavDefer.OnStart();
                    DetClock.StartFrame = _startFrame;
                    Time.timeScale = 1f;
                    if (Time.maximumDeltaTime < DetClock.Step) Time.maximumDeltaTime = (float)DetClock.Step;
                    SpawnOrder.Apply();
                    Reseed();
                }
                ProbeTap.Release();
                _out.WriteLine($"{{\"start\":{_startFrame},\"tt\":{Bits(Time.time)},\"wall\":{Time.realtimeSinceStartup.ToString(CultureInfo.InvariantCulture)},\"capture\":{Bits(Time.captureDeltaTime)},\"maxdt\":{Bits(Time.maximumDeltaTime)},\"fixed\":{Bits(Time.fixedDeltaTime)},\"todfrac\":{Bits(TodFraction())},\"navbuilding\":{UnityNavBuilding().Count}}}");
            }
            var f = Time.frameCount - _startFrame;
            ProbeTap.AtFrame(f);
            var sb = new StringBuilder(128).Append("{\"f\":").Append(f).Append(",\"tt\":").Append(Bits(Time.time))
                .Append(",\"dt\":").Append(Bits(Time.deltaTime)).Append(",\"ft\":").Append(Bits(Time.fixedTime)).Append(",\"s\":").Append(RandTap.Ints(Random.state))
                .Append(",\"n\":").Append(BaseNetworkable.serverEntities.Count)
                .Append(",\"uid\":").Append(Commands.Server()?.GetLastUIDGiven() ?? 0);
            if (_hashEvery > 0 && f % _hashEvery == 0 && !Off("hash")) sb.Append(",\"h\":\"").Append(EntityHash().ToString("x16")).Append('"');
            _out.WriteLine(sb.Append('}').ToString());
            if (f == 0 && Environment.GetEnvironmentVariable("RSF_DET_START_SAVE") == "1") SaveTo("det-start.sav");
            if (f == 0 && Environment.GetEnvironmentVariable("RSF_TAP_NAV") == "1") NavTileTap.SaveStart(_dir);
            if (f == 0) DetNav.SaveCache(_dir);
            // the navmesh once the start's dwellings and dungeons built their tiles (world checks load it)
            if (Environment.GetEnvironmentVariable("RSF_TAP_NAVSAVE") is string at && f.ToString() == at) NavTileTap.SaveStart(_dir);
            if (f == 0 || f >= _frames) Dump(f);
            if (f < _frames) return;
            if (!Boundary) Finish(f);
            else if (!_finishing)
            {
                _finishing = true;
                PreUpdateHook.StartOfFrame += FinishAtBoundary;
            }
        }

        /// RSF_DET_ENDSAVE=boundary: the end save at the next frame's start (PreUpdateHook.StartOfFrame),
        /// after the whole of frame FRAMES (its LateUpdate invokes too), where ours' step ends; default:
        /// inside frame FRAMES' ServerMgr.Update.
        private static readonly bool Boundary = Environment.GetEnvironmentVariable("RSF_DET_ENDSAVE") == "boundary";
        private static bool _finishing;

        private static void FinishAtBoundary()
        {
            PreUpdateHook.StartOfFrame -= FinishAtBoundary;
            Finish(_frames);
        }

        private static float _navSince = -1;
        private static readonly float NavWaitMax = Environment.GetEnvironmentVariable("RSF_DET_NAVWAIT") is string s ? float.Parse(s, CultureInfo.InvariantCulture) : 0;

        /// Unity navmesh builds (monuments, dungeons, dynamic) finish on worker threads at wall-clock
        /// frames: RSF_DET_NAVWAIT=&lt;s&gt; makes the start frame wait for them (game time is frozen
        /// meanwhile), at most s. Off by default: on the small map one monument never reports done,
        /// and no parting was traced to a build.
        private static bool NavBuilding()
        {
            if (NavWaitMax <= 0) return false;
            var now = UnityEngine.Time.realtimeSinceStartup;
            if (_navSince < 0) _navSince = now;
            var building = UnityNavBuilding();
            if (building.Count == 0 || now - _navSince > NavWaitMax)
            {
                Debug.Log($"[rsf-det] start after {now - _navSince:F1} s navmesh wait, still building: {string.Join(",", building)}");
                return false;
            }
            return true;
        }

        /// Unity (Gen1) navmeshes still building: their async builds land on wall-clock frames, so a
        /// non-zero count in the start line is a run whose NPC navigation may not repeat.
        private static List<string> UnityNavBuilding()
        {
            var building = new List<string>();
            foreach (var m in UnityEngine.Object.FindObjectsOfType<MonumentNavMesh>()) if (m.enabled && m.IsBuilding) building.Add(m.name);
            foreach (var m in UnityEngine.Object.FindObjectsOfType<DungeonNavmesh>()) if (m.enabled && m.IsBuilding) building.Add(m.name);
            foreach (var m in UnityEngine.Object.FindObjectsOfType<DynamicNavMesh>()) if (m.enabled && m.IsBuilding) building.Add(m.name);
            return building;
        }

        private static void Reseed()
        {
            Random.InitState(DetClock.Seed);
            DetClock.ResetIds(_dir);
            RandIsolate.Reseed();
            var buried = AccessTools.Field(typeof(BuriedItems), "Random");
            // static readonly: FieldInfo.SetValue still writes it on Mono
            buried?.SetValue(null, new System.Random(DetClock.Seed));
        }

        private static void Finish(int f)
        {
            _done = true;
            DetNavDefer.Summary("frames");
            var t0 = Time.realtimeSinceStartup;
            var ok = SaveTo("det-end.sav");
            _out.Dispose();
            RandCensus.Close();
            FillTap.Close();
            InvokeLog.Close();
            InvokeRegLog.Close();
            SpawnLog.Close();
            InputLock.Close();
            DetClock.CloseIds();
            File.WriteAllText(Path.Combine(_dir, "det-done.json"),
                $"{{\"frames\":{f},\"saved\":{(ok ? "true" : "false")},\"tt\":{Time.time.ToString("R", CultureInfo.InvariantCulture)},\"wall\":{Time.realtimeSinceStartup.ToString(CultureInfo.InvariantCulture)},\"save_s\":{(Time.realtimeSinceStartup - t0).ToString(CultureInfo.InvariantCulture)},\"rewritten\":{DetClock.Rewritten}{InputLock.Summary()}}}");
            Debug.Log("[rsf-det] done at frame " + f);
            TapMod.StopSoon();
        }

        private static bool SaveTo(string name)
        {
            var ok = SaveRestore.Save(true);
            var src = ConVar.Server.rootFolder + "/" + World.SaveFileName;
            if (ok && File.Exists(src)) File.Copy(src, Path.Combine(_dir, name), true);
            return ok;
        }

        /// Sum over server entities of FNV(net id, prefab, flags, position, rotation, health bits):
        /// independent of the realm's iteration order.
        private static ulong EntityHash(StringBuilder dump = null)
        {
            ulong sum = 0;
            foreach (var n in BaseNetworkable.serverEntities)
            {
                if (n == null || n.net == null) continue;
                var h = OneHash(n);
                dump?.Append(n.net.ID.Value).Append(' ').Append(n.ShortPrefabName).Append(' ').Append(h.ToString("x16")).Append('\n');
                sum += h;
            }
            return sum;
        }

        /// RSF_DET_DUMP=1: one "netid prefab hash" line per entity at frame 0 and the end frame.
        private static void Dump(int f)
        {
            if (Environment.GetEnvironmentVariable("RSF_DET_DUMP") != "1") return;
            var sb = new StringBuilder(1 << 16);
            EntityHash(sb);
            File.WriteAllText(Path.Combine(_dir, $"det-ents-{f}.txt"), sb.ToString());
        }

        private static ulong OneHash(BaseNetworkable n)
        {
            {
                var h = 14695981039346656037UL;
                void Mix(ulong v) { h = (h ^ v) * 1099511628211UL; }
                Mix(n.net.ID.Value);
                Mix(n.prefabID);
                var tr = n.transform;
                var p = tr.localPosition;
                var r = tr.localRotation;
                Mix((uint)BitConverter.SingleToInt32Bits(p.x)); Mix((uint)BitConverter.SingleToInt32Bits(p.y)); Mix((uint)BitConverter.SingleToInt32Bits(p.z));
                Mix((uint)BitConverter.SingleToInt32Bits(r.x)); Mix((uint)BitConverter.SingleToInt32Bits(r.y));
                Mix((uint)BitConverter.SingleToInt32Bits(r.z)); Mix((uint)BitConverter.SingleToInt32Bits(r.w));
                if (n is BaseEntity e) Mix((ulong)(int)e.flags);
                if (n is BaseCombatEntity c) Mix((uint)BitConverter.SingleToInt32Bits(c.health));
                return h;
            }
        }

        private static string Bits(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString(CultureInfo.InvariantCulture);

        /// `TOD_Time.timeFraction` (firstpass, not referenced): the clock's unsaved sub-step carry.
        private static float TodFraction()
        {
            var t = AccessTools.TypeByName("TOD_Time");
            var c = t == null ? null : UnityEngine.Object.FindObjectOfType(t);
            var f = t == null ? null : AccessTools.Field(t, "timeFraction");
            return c != null && f != null ? (float)f.GetValue(c) : float.NaN;
        }

        private static double EnvDouble(string name, double fallback) =>
            double.TryParse(Environment.GetEnvironmentVariable(name), NumberStyles.Float, CultureInfo.InvariantCulture, out var v) && v > 0 ? v : fallback;
    }
}
