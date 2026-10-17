using System.Collections.Generic;
using System.Reflection;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>Read-only access to game state the public API hides or only exposes with log spam.</summary>
    internal static class Game
    {
        private static Dictionary<string, string> _guidToPath;

        /// <summary>GameManifest.GUIDToPath without its warning log; unknown guids come back as "guid:&lt;guid&gt;".</summary>
        public static string GuidPath(string guid)
        {
            if (_guidToPath == null)
            {
                GameManifest.Load();
                _guidToPath = (Dictionary<string, string>)AccessTools.Field(typeof(GameManifest), "guidToPath").GetValue(null);
            }
            return _guidToPath.TryGetValue(guid, out var path) ? path : "guid:" + guid;
        }

        /// <summary>StringPool's live id → string table, which includes runtime StringPool.Add entries the manifest lacks.</summary>
        public static Dictionary<uint, string> StringPoolById()
        {
            StringPool.Init();
            return (Dictionary<uint, string>)AccessTools.Field(typeof(StringPool), "toString").GetValue(null);
        }

        /// <summary>Loaded prefab root for a manifest path; null when it fails to load.</summary>
        public static GameObject Prefab(string path)
        {
            try { return GameManager.server.FindPrefab(path); }
            catch { return null; }
        }

        /// <summary>Entity prefab paths from the manifest with their StringPool ids, sorted by path.</summary>
        public static List<KeyValuePair<string, uint>> Entities()
        {
            var list = new List<KeyValuePair<string, uint>>();
            foreach (var path in GameManifest.Current.entities)
                if (!string.IsNullOrEmpty(path)) list.Add(new KeyValuePair<string, uint>(path, StringPool.Get(path)));
            list.Sort((a, b) => string.CompareOrdinal(a.Key, b.Key));
            return list;
        }

        public static object Try<T>(System.Func<T> f)
        {
            try { return f(); }
            catch (System.Exception ex) { return "<error: " + ex.GetType().Name + ">"; }
        }

        public static object Static(System.Type type, string member)
        {
            const BindingFlags flags = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;
            var f = type.GetField(member, flags);
            if (f != null) return f.GetValue(null);
            return type.GetProperty(member, flags)?.GetValue(null);
        }
    }
}
