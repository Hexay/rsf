using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// Every BaseNetworkable.Spawn as a tap.jsonl `spawn` record (TapWriter.Spawn): the replay's world
    /// pins take an unsaved entity's spawn time from it instead of guessing from first-seen sends.
    /// </summary>
    internal static class SpawnTap
    {
        private static TapWriter _tap;

        public static void Arm(Harmony harmony, TapWriter tap)
        {
            _tap = tap;
            harmony.Patch(AccessTools.Method(typeof(BaseNetworkable), nameof(BaseNetworkable.Spawn)),
                prefix: new HarmonyMethod(typeof(SpawnTap), nameof(Prefix)),
                postfix: new HarmonyMethod(typeof(SpawnTap), nameof(Postfix)));
        }

        // A save record arrives with its net id already assigned.
        private static void Prefix(BaseNetworkable __instance, out bool __state) => __state = __instance.net != null;

        private static void Postfix(BaseNetworkable __instance, bool __state)
        {
            if (__instance.net == null) return;
            _tap?.Spawn(__instance.net.ID.Value, __instance.prefabID, __state, Population(__instance));
        }

        // Saved forDisk only (BaseEntity.Save), so no snapshot carries it; SpawnHandler.TrySpawn sets it before Spawn.
        private static uint Population(BaseNetworkable e)
        {
            var s = e.GetComponent<Spawnable>();
            return s != null && s.Population != null ? s.Population.FilenameStringId : 0;
        }
    }
}
