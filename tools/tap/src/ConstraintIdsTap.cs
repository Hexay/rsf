using System;
using System.Globalization;
using System.IO;
using HarmonyLib;
using Rsf.Truth;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// RSF_TAP_CONSTRAINT_IDS=1: cids.txt, one `cids <event> <net id> <prefab> frame <n> <PxIds.Constraints>` line
    /// whenever the scene's constraint IDs (the solve order, research/vehicles/wheelcollider.md § Solve order)
    /// changed since the last line, checked after each entity's creation (GameManager.CreateEntity: its components'
    /// vehicles and joints), Spawn, DoServerDestroy, and CarShapesTap's car and ram events.
    /// </summary>
    internal static class ConstraintIdsTap
    {
        private static StreamWriter _out;
        private static long _scene;
        private static string _last;

        public static void Arm(Harmony harmony, string dir)
        {
            if (Environment.GetEnvironmentVariable("RSF_TAP_CONSTRAINT_IDS") != "1") return;
            _out = new StreamWriter(Path.Combine(dir, "cids.txt")) { AutoFlush = true };
            harmony.Patch(AccessTools.Method(typeof(GameManager), nameof(GameManager.CreateEntity)),
                postfix: new HarmonyMethod(typeof(ConstraintIdsTap), nameof(CreatePostfix)));
            // inside CreateEntity: the raw instantiate, the move into the entity scene, the activation
            harmony.Patch(AccessTools.Method(AccessTools.TypeByName("Facepunch.Instantiate"), "GameObject", new[] { typeof(GameObject), typeof(Vector3), typeof(Quaternion) }),
                postfix: new HarmonyMethod(typeof(ConstraintIdsTap), nameof(InstPostfix)));
            harmony.Patch(AccessTools.Method(typeof(GameManager), "Instantiate", new[] { typeof(string), typeof(Vector3), typeof(Quaternion) }),
                postfix: new HarmonyMethod(typeof(ConstraintIdsTap), nameof(MovedPostfix)));
            harmony.Patch(AccessTools.Method(typeof(PoolableEx), nameof(PoolableEx.AwakeFromInstantiate)),
                postfix: new HarmonyMethod(typeof(ConstraintIdsTap), nameof(AwakePostfix)));
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)),
                postfix: new HarmonyMethod(typeof(ConstraintIdsTap), nameof(SpawnPostfix)));
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), "DoServerDestroy"),
                postfix: new HarmonyMethod(typeof(ConstraintIdsTap), nameof(DestroyPostfix)));
            Debug.Log("[rsf-tap] constraint ids: CreateEntity, Spawn, DoServerDestroy patched");
        }

        private static void CreatePostfix(BaseEntity __result) => Note(__result, "create");

        private static void InstPostfix(GameObject __result) => Note(__result?.GetComponent<BaseEntity>(), "inst");

        private static void MovedPostfix(GameObject __result) => Note(__result?.GetComponent<BaseEntity>(), "moved");

        private static void AwakePostfix(GameObject gameObject) => Note(gameObject?.GetComponent<BaseEntity>(), "awake");

        private static void SpawnPostfix(BaseNetworkable __instance) => Note(__instance as BaseEntity, "spawn");

        private static void DestroyPostfix(BaseNetworkable __instance) => Note(__instance as BaseEntity, "destroy");

        /// A `cids` line after `tag` on `e` when the constraint IDs changed; the scene comes from the first Rigidbody seen.
        internal static void Note(BaseEntity e, string tag)
        {
            if (_out == null || e == null) return;
            try
            {
                if (_scene == 0) _scene = PxIds.SceneOf(e.GetComponentInChildren<Rigidbody>());
                var s = PxIds.Constraints(_scene);
                if (s == "" || s == _last) return;
                _last = s;
                var id = (e.net?.ID.Value ?? 0).ToString(CultureInfo.InvariantCulture);
                _out.WriteLine("cids " + tag + " " + id + " " + e.ShortPrefabName + " frame " + Time.frameCount.ToString(CultureInfo.InvariantCulture) + " " + s);
            }
            catch (Exception ex) { Debug.LogWarning("[rsf-tap] constraint ids: " + ex); }
        }
    }
}
