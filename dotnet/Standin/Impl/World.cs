using System;
using System.Collections.Generic;
using System.Linq;
using Rsf.Standin;

namespace Rsf.Standin
{
    public static class Proxy
    {
        /// A stand-in game type through its hidden Chain ctor (no vanilla ctor body runs); a plugin's own
        /// type through its parameterless ctor.
        public static object Create(Type t)
        {
            if (t.IsAbstract) return null;
            return t.GetConstructor(new[] { typeof(Chain) }) is { } chain ? chain.Invoke(new object[] { default(Chain) }) : Activator.CreateInstance(t, true);
        }
    }

    /// What the stand-in reads of the server; set by RsfHost (the stand-in cannot reference it).
    public static partial class RsfWorld
    {
        /// Proxies of every live server entity.
        public static Func<IEnumerable<UnityEngine.Object>> Live = () => Array.Empty<UnityEngine.Object>();
        /// A prefab's template GameObject by path, or null.
        public static Func<string, UnityEngine.GameObject> Prefab = _ => null;
        public static GameManifest Manifest;
        public static TOD_Sky Sky;

        /// Live proxies plus the GameObjects plugins created themselves.
        public static IEnumerable<UnityEngine.Object> All() => Live().Concat(Created.Where(o => !o.rsfDestroyed));
        public static readonly List<UnityEngine.Object> Created = new();
    }
}

namespace UnityEngine
{
    public partial class Object
    {
        static IEnumerable<Object> Of(Type t) =>
            RsfWorld.All().SelectMany(o => o is GameObject g ? g.rsfComponents.Cast<Object>().Prepend(g) : new[] { o })
                .Where(o => t.IsInstanceOfType(o) && !o.rsfDestroyed).Distinct();

        public static T[] FindObjectsOfType<T>() where T : Object => Of(typeof(T)).Cast<T>().ToArray();
        public static T[] FindObjectsOfType<T>(bool includeInactive) where T : Object => FindObjectsOfType<T>();
        public static Object[] FindObjectsOfType(Type type) => Of(type).ToArray();
        public static Object[] FindObjectsOfType(Type type, bool includeInactive) => Of(type).ToArray();
        public static T FindObjectOfType<T>() where T : Object => Of(typeof(T)).Cast<T>().FirstOrDefault();
        public static T FindObjectOfType<T>(bool includeInactive) where T : Object => FindObjectOfType<T>();
        public static Object FindObjectOfType(Type type) => Of(type).FirstOrDefault();
        public static T[] FindObjectsByType<T>(FindObjectsSortMode sortMode) where T : Object => FindObjectsOfType<T>();
        public static T FindFirstObjectByType<T>() where T : Object => FindObjectOfType<T>();
        public static T[] FindObjectsByType<T>(FindObjectsInactive findObjectsInactive, FindObjectsSortMode sortMode) where T : Object => FindObjectsOfType<T>();
        public static Object[] FindObjectsByType(Type type, FindObjectsSortMode sortMode) => Of(type).ToArray();
        public static Object[] FindObjectsByType(Type type, FindObjectsInactive findObjectsInactive, FindObjectsSortMode sortMode) => Of(type).ToArray();
        public static T FindFirstObjectByType<T>(FindObjectsInactive findObjectsInactive) where T : Object => FindObjectOfType<T>();
        public static T FindAnyObjectByType<T>() where T : Object => FindObjectOfType<T>();
        public static T FindAnyObjectByType<T>(FindObjectsInactive findObjectsInactive) where T : Object => FindObjectOfType<T>();
        public static Object FindFirstObjectByType(Type type) => Of(type).FirstOrDefault();
        public static Object FindAnyObjectByType(Type type) => Of(type).FirstOrDefault();
        public static Object FindFirstObjectByType(Type type, FindObjectsInactive findObjectsInactive) => Of(type).FirstOrDefault();
        public static Object FindAnyObjectByType(Type type, FindObjectsInactive findObjectsInactive) => Of(type).FirstOrDefault();

        public static void Destroy(Object obj) => Behaviours.Destroyed(obj);
        public static void Destroy(Object obj, float t) => Behaviours.Destroyed(obj);
        public static void DestroyImmediate(Object obj) => Behaviours.Destroyed(obj);
        public static void DestroyImmediate(Object obj, bool allowDestroyingAssets) => Behaviours.Destroyed(obj);
    }

    public partial class Resources
    {
        // Unity also returns loaded prefabs and assets here; only live objects are known.
        public static T[] FindObjectsOfTypeAll<T>() where T : Object => Object.FindObjectsOfType<T>();
        public static Object[] FindObjectsOfTypeAll(Type type) => Object.FindObjectsOfType(type);
    }
}

public partial class GameManager
{
    public UnityEngine.GameObject FindPrefab(string prefab) => RsfWorld.Prefab(prefab?.ToLowerInvariant() ?? "");
    public UnityEngine.GameObject FindPrefab(uint prefabID) => FindPrefab(StringPool.Get(prefabID));
    public UnityEngine.GameObject FindPrefab(BaseEntity ent) => ent == null ? null : FindPrefab(ent.PrefabName);
}

public partial class GameManifest
{
    public static GameManifest Current => RsfWorld.Manifest;
    public static void Load() { }

    // ResourceRef.Get: there is no FileSystem; a guid known as a prefab path is that prefab's template.
    internal static UnityEngine.Object GUIDToObject(string guid) =>
        GUIDToPath(guid) is { Length: > 0 } path ? RsfWorld.Prefab(path) : null;
}

public partial class TOD_Sky
{
    public static TOD_Sky Instance => RsfWorld.Sky;
    public static List<TOD_Sky> Instances => RsfWorld.Sky == null ? new List<TOD_Sky>() : new List<TOD_Sky> { RsfWorld.Sky };
}

public partial class BasePlayer
{
    ProtoBuf.PersistantPlayer rsfPersistant;

    // TODO: the server's persisted blueprints; plugin changes stay in the proxy for now.
    public ProtoBuf.PersistantPlayer PersistantPlayerInfo
    {
        get => rsfPersistant ??= new ProtoBuf.PersistantPlayer { unlockedItems = new List<int>() };
        set => rsfPersistant = value;
    }
}
