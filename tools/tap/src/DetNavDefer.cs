using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;
using HarmonyLib;
using Rust.Ai.Gen2.Nav;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// Synchronous RustNav tile builds, same tiles for less wall time (RSF_DET_NAVDEFER=0: off).
    /// Inside a window (a synchronous RustNavmesh constructor; one RebuildTilesInBounds call;
    /// SaveRestore.Load before the start frame) a synchronous enqueue collects the tile's geometry at
    /// once, as vanilla does, but defers the build; the window's end, a door-gate reassert, or (boot)
    /// a read of a navmesh with deferred tiles builds them in parallel and adds them in request order.
    /// A tile requested again before the flush is built once, from its last request: vanilla adds the
    /// earlier builds only to replace them unread (boot: 777 oilrig and lab rebuilds of 101 tiles).
    /// Poly ref values (tile slot and salt) can differ; they differ between two vanilla runs too.
    /// </summary>
    internal static class DetNavDefer
    {
        private static readonly Type Builder = typeof(BackgroundTileBuilder);
        private static readonly Type CollectType = AccessTools.Inner(Builder, "TileCollectRequest");
        private static readonly FieldInfo Cancellations = AccessTools.Field(Builder, "tileCancellations");
        private static readonly FieldInfo Cancellation = AccessTools.Field(CollectType, "cancellation");
        private static readonly MethodInfo Cancel = AccessTools.Method(AccessTools.Inner(Builder, "TileCancellation"), "Cancel");
        private static readonly MethodInfo Collect = AccessTools.Method(Builder, "DoInitialWorkOnMainThread");
        private static readonly MethodInfo Build = AccessTools.Method(Builder, "DoWorkFromBackgroundThread");
        private static readonly MethodInfo AddTile = AccessTools.Method(Builder, "AddSingleBuiltTileOnMainThread");

        // RustNavmesh methods that read tiles or poly flags: a call flushes first
        private static readonly string[] Reads =
        {
            "IsBuilt", "GetTile", "SetDoorPolyFlagsForRefs", "SetDoorPolyFlags", "GetTilePolysInternal", "ResetDoorPolyFlagsToOpen",
            "SamplePosition", "SamplePositionPoly", "Raycast", "Move", "CalculatePath", "IsValidPolyRef", "CorridorMove",
            "CorridorOptimizeAndMove", "CorridorMoveTargetPosition", "CorridorFindCorners", "CorridorIsValid",
            "CorridorOptimizeVisibility", "FindDistanceToWall", "FindDonutPointsInCircle", "Save", "BeginSave",
            "FillDebugDrawProto", "FillDebugDrawProtoForTile", "GetTilePolysWithStateInternal", "Dispose",
        };

        private static readonly List<(BackgroundTileBuilder b, RustNavmesh nav, object req)> Pending = new List<(BackgroundTileBuilder, RustNavmesh, object)>();
        private static int _ctors, _calls, _deferred, _flushes;
        // _reassert: Pending holds RebuildTilesInBounds tiles, whose door gates vanilla applies before the call returns
        private static bool _busy, _boot = true, _load, _reassert, _far;
        private static Harmony _harmony;
        private static readonly List<MethodBase> Guarded = new List<MethodBase>();
        internal static readonly Dictionary<string, int> FlushedBy = new Dictionary<string, int>();

        public static void Arm(Harmony h)
        {
            _harmony = h;
            h.Patch(AccessTools.Method(Builder, "EnqueueOnMainThread"), prefix: new HarmonyMethod(typeof(DetNavDefer), nameof(EnqueuePrefix)),
                postfix: new HarmonyMethod(typeof(DetNavDefer), nameof(EnqueuePostfix)));
            var ctor = AccessTools.GetDeclaredConstructors(typeof(RustNavmesh)).First(c => c.GetParameters().FirstOrDefault()?.ParameterType == Builder && c.GetParameters().Length == 8);
            h.Patch(ctor, prefix: new HarmonyMethod(typeof(DetNavDefer), nameof(CtorPrefix)), postfix: new HarmonyMethod(typeof(DetNavDefer), nameof(CtorPostfix)));
            h.Patch(AccessTools.Method(typeof(SaveRestore), nameof(SaveRestore.Load)),
                prefix: new HarmonyMethod(typeof(DetNavDefer), nameof(Open)), finalizer: new HarmonyMethod(typeof(DetNavDefer), nameof(LoadFinalizer)));
            h.Patch(AccessTools.Method(typeof(RustNavigation), nameof(RustNavigation.RebuildTilesInBounds)),
                prefix: new HarmonyMethod(typeof(DetNavDefer), nameof(CallPrefix)), finalizer: new HarmonyMethod(typeof(DetNavDefer), nameof(CallFinalizer)));
            h.Patch(AccessTools.Method(typeof(RustNavDoorGates), nameof(RustNavDoorGates.FlushTileReasserts)),
                prefix: new HarmonyMethod(typeof(DetNavDefer), nameof(ReassertPrefix)));
            var guard = new HarmonyMethod(typeof(DetNavDefer), nameof(ReadPrefix));
            foreach (var m in AccessTools.GetDeclaredMethods(typeof(RustNavmesh)).Where(m => Reads.Contains(m.Name) && !m.IsStatic))
            {
                h.Patch(m, prefix: guard);
                Guarded.Add(m);
            }
        }

        private static void CtorPrefix(bool synchronous) { if (synchronous) _ctors++; }

        private static void CtorPostfix(bool synchronous)
        {
            if (!synchronous) return;
            _ctors--;
            Flush("ctor");
        }

        private static void Open() { if (_boot) _load = true; }

        private static Exception LoadFinalizer(Exception __exception)
        {
            if (_load)
            {
                _load = false;
                Flush("SaveRestore.Load");
            }
            return __exception;
        }

        // One RebuildTilesInBounds call (outside boot's window): its tiles build together; vanilla reads
        // none of them before the call's closing FlushTileReasserts.
        private static void CallPrefix() { if (!_load) _calls++; }

        private static Exception CallFinalizer(Exception __exception)
        {
            if (!_load && --_calls == 0) Flush("call");
            return __exception;
        }

        private static void ReassertPrefix()
        {
            if (!_load && !_busy) Flush("call");
        }

        /// The start frame: boot's window is over and the read guards go (no window then spans foreign code).
        public static void OnStart()
        {
            if (_harmony == null || !_boot) return;
            _boot = false;
            Flush("start");
            var guard = AccessTools.Method(typeof(DetNavDefer), nameof(ReadPrefix));
            foreach (var m in Guarded) _harmony.Unpatch(m, guard);
            Summary("boot");
        }

        public static void Summary(string phase)
        {
            if (_harmony == null) return;
            Debug.Log($"[rsf-det] nav defer {phase}: {_deferred} synchronous tile builds deferred, {_flushes} flushes ({string.Join(", ", FlushedBy.Select(kv => kv.Key + " " + kv.Value))})");
            _deferred = _flushes = 0;
            FlushedBy.Clear();
        }

        private static void ReadPrefix(RustNavmesh __instance, MethodBase __originalMethod)
        {
            if (!_busy && Pending.Any(p => p.nav == __instance)) Flush(__originalMethod.Name);
        }

        private static bool EnqueuePrefix(BackgroundTileBuilder __instance, RustNavmesh navmesh, int tx, int ty, bool synchronous, ref bool __result)
        {
            if (!synchronous || (_ctors <= 0 && _calls <= 0 && !_load) || _busy || navmesh == null) return true;
            _busy = true;
            try
            {
                // vanilla culls it (its own tile only): no flush for the GetTile in there
                if (navmesh.IsTileFarFromShore(tx, ty)) return _far = true;
                if (_ctors <= 0) _reassert = true;
                // vanilla's synchronous branch up to the build (BackgroundTileBuilder.EnqueueOnMainThread)
                var cancellations = (IDictionary)Cancellations.GetValue(__instance);
                object key = (navmesh, tx, ty);
                if (cancellations.Contains(key)) Cancel.Invoke(cancellations[key], null);
                var collect = Activator.CreateInstance(CollectType, tx, ty, navmesh);
                cancellations[key] = Cancellation.GetValue(collect);
                BakeStats.OnTileQueued();
                navmesh.JoinSaveForSynchronousMutation("A synchronous navmesh tile rebuild");
                Pending.Add((__instance, navmesh, Collect.Invoke(__instance, new[] { collect })));
                _deferred++;
                __result = true;
                return false;
            }
            finally { _busy = _far; }
        }

        private static void EnqueuePostfix()
        {
            if (!_far) return;
            _far = _busy = false;
        }

        private static bool Flush(string by)
        {
            if (Pending.Count == 0 || _busy) return false;
            _busy = true;
            try
            {
                var jobs = Pending.ToArray();
                Pending.Clear();
                var results = new object[jobs.Length];
                // a superseded request's cancellation is set: its build returns at once and its add frees it
                Parallel.For(0, jobs.Length, new ParallelOptions { MaxDegreeOfParallelism = Math.Min(8, Environment.ProcessorCount) },
                    i => results[i] = Build.Invoke(jobs[i].b, new[] { jobs[i].req, CancellationToken.None }));
                for (var i = 0; i < jobs.Length; i++) AddTile.Invoke(jobs[i].b, new[] { results[i], false });
                if (_reassert) RustNavDoorGates.FlushTileReasserts();
                _reassert = false;
                _flushes++;
                FlushedBy[by] = FlushedBy.TryGetValue(by, out var n) ? n + 1 : 1;
                return true;
            }
            finally { _busy = false; }
        }
    }
}
