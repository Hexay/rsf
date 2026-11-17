using System.Text.Json;
using Rsf.Standin;

namespace RsfHost;

/// Prefab templates (GameManager.FindPrefab, GameObjectRef.Get) built on first use from truth entities.json:
/// a GameObject holding a proxy of the prefab's entity type with its serialized fields. GameManifest.Current
/// lists the same prefabs. GameObjectRef guids are the prefab paths themselves (guidToPath maps path → path).
static class Prefabs
{
    static readonly Dictionary<string, JsonElement> fields = new();
    static readonly Dictionary<string, UnityEngine.GameObject?> templates = new();
    static JsonDocument? doc;

    public static void Load(string truthDir)
    {
        var path = Path.Combine(truthDir, "entities.json");
        if (!File.Exists(path)) return;
        Entities.LoadPrefabs(path);
        doc = JsonDocument.Parse(File.ReadAllBytes(path));
        foreach (var e in doc.RootElement.EnumerateArray())
            if (e.TryGetProperty("fields", out var f)) fields[(e.GetProperty("path").GetString() ?? "").ToLowerInvariant()] = f;
        var manifest = (GameManifest)Proxy.Create(typeof(GameManifest));
        manifest.entities = Entities.Prefabs.Values.Select(p => p.Path).Distinct().ToArray();
        GameManifest.guidToPath = manifest.entities.ToDictionary(p => p, p => p);
        manifest.pooledStrings = StringPool.toString?.Select(kv => new GameManifest.PooledString { hash = kv.Key, str = kv.Value }).ToArray()
            ?? Array.Empty<GameManifest.PooledString>();
        // Every prefab, as the pooled prefab paths (guid = path, as above); `pool` is not in truth.
        manifest.prefabProperties = manifest.pooledStrings.Where(s => s.str.EndsWith(".prefab", StringComparison.Ordinal))
            .Select(s => new GameManifest.PrefabProperties { name = s.str, guid = s.str, hash = s.hash }).ToArray();
        RsfWorld.Manifest = manifest;
        RsfWorld.Prefab = Template;
        // FileSystem.Backend.cache: the prefab paths as keys (Build enumerates them); loads still throw.
        var backend = (AssetBundleBackend)Proxy.Create(typeof(AssetBundleBackend));
        foreach (var p in manifest.entities) backend.cache[p] = null!;
        FileSystem.Backend = backend;
    }

    public static GameObjectRef Ref(string path) => new() { guid = path.ToLowerInvariant() };

    /// A new entity proxy gets its prefab's serialized fields, as an instantiated prefab has them.
    public static void Fill(UnityEngine.Component c, string path)
    {
        if (fields.TryGetValue(path, out var f)) TruthObjects.Populate(c, f);
    }

    static UnityEngine.GameObject? Template(string path)
    {
        if (templates.TryGetValue(path, out var go)) return go;
        var prefab = Entities.Prefabs.Values.FirstOrDefault(p => p.Path == path);
        go = null;
        if (prefab.Type is { IsAbstract: false } t && Proxy.Create(t) is UnityEngine.Component c)
        {
            if (fields.TryGetValue(path, out var f)) TruthObjects.Populate(c, f);
            if (c is BaseNetworkable n)
            {
                n._prefabName = path;
                n.prefabID = StringPool.Get(path);
            }
            c.name = Path.GetFileNameWithoutExtension(path);
            go = c.gameObject;
            if (c is BasePlayer p) Players.AttachParts(p);
        }
        templates[path] = go;
        return go;
    }

    /// ItemDefinition.GetComponent<ItemModX>(): the item's serialized mods on its GameObject.
    public static void AttachItemMods(ItemDefinition def, JsonElement item)
    {
        if (!item.TryGetProperty("components", out var comps) || comps.ValueKind != JsonValueKind.Array) return;
        foreach (var c in comps.EnumerateArray())
            if (TruthObjects.Create(c, typeof(ItemMod)) is UnityEngine.Component mod) def.gameObject.Attach(mod);
    }
}
