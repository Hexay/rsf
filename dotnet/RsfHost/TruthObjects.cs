using System.Collections;
using System.Globalization;
using System.Reflection;
using System.Text.Json;
using Rsf.Standin;

namespace RsfHost;

/// Fills stand-in objects from the truth dump's serialized form (`{"$type": T, field: value…}` in
/// entities.json fields and items.json components): primitives, enums, Unity vectors, GameObjectRef paths,
/// arrays/lists and nested objects. A value it cannot convert leaves the field default.
static class TruthObjects
{
    const BindingFlags Inst = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    static readonly Assembly Standin = typeof(BaseEntity).Assembly;

    public static object? Create(JsonElement e, Type fallback)
    {
        var t = e.TryGetProperty("$type", out var tn) && Standin.GetType(tn.GetString() ?? "") is { } named ? named : fallback;
        var o = Proxy.Create(t);
        if (o != null) Populate(o, e);
        return o;
    }

    public static void Populate(object target, JsonElement fields)
    {
        if (fields.ValueKind != JsonValueKind.Object) return;
        foreach (var p in fields.EnumerateObject())
        {
            if (p.Name.StartsWith('$')) continue;
            if (target.GetType().GetField(p.Name, Inst) is not { IsInitOnly: false } f) continue;
            try { if (Convert(p.Value, f.FieldType, f.GetValue(target)) is var (ok, v) && ok) f.SetValue(target, v); }
            catch (Exception) { }
            if (f.FieldType == typeof(ItemDefinition) && f.GetValue(target) == null && p.Value.ValueKind == JsonValueKind.String
                && p.Value.GetString() is { } s && s.StartsWith("item:"))
                pending.Add((target, f, s[5..]));
        }
        if (target is UnityEngine.Object u && fields.TryGetProperty("$name", out var n)) u.name = n.GetString();
    }

    // Gotcha: items.json's own mods (ItemModUnwrap's LootSpawn) reference items before ItemManager has them.
    static readonly List<(object Target, FieldInfo Field, string Name)> pending = new();

    /// Sets the item references made before ItemManager was filled.
    public static void ResolveItems()
    {
        foreach (var (t, f, name) in pending) f.SetValue(t, ItemManager.FindItemDefinition(name));
        pending.Clear();
    }

    static (bool, object?) Convert(JsonElement v, Type t, object? current)
    {
        // Unity never deserializes a null GameObjectRef: an unset one has an empty guid.
        if (v.ValueKind == JsonValueKind.Null) return t == typeof(GameObjectRef) ? (true, new GameObjectRef()) : (!t.IsValueType, null);
        if (t == typeof(string)) return (true, v.ValueKind == JsonValueKind.String ? v.GetString() : v.ToString());
        if (t.IsEnum)
            return v.ValueKind == JsonValueKind.Number ? (true, Enum.ToObject(t, v.GetInt64()))
                : Enum.TryParse(t, v.GetString(), out var en) ? (true, en) : (false, null);
        if (t.IsPrimitive)
            return v.ValueKind switch
            {
                JsonValueKind.True or JsonValueKind.False => (true, System.Convert.ChangeType(v.GetBoolean(), t)),
                JsonValueKind.Number => (true, System.Convert.ChangeType(v.GetDouble(), t, CultureInfo.InvariantCulture)),
                JsonValueKind.String => (true, System.Convert.ChangeType(v.GetString(), t, CultureInfo.InvariantCulture)),
                _ => (false, null),
            };
        if (t == typeof(GameObjectRef) && v.ValueKind == JsonValueKind.String) return (true, Prefabs.Ref(v.GetString()!));
        if (t == typeof(ItemDefinition) && v.ValueKind == JsonValueKind.String && v.GetString()!.StartsWith("item:"))
            return (true, ItemManager.FindItemDefinition(v.GetString()![5..]));
        if (t.IsArray && v.ValueKind == JsonValueKind.Array)
        {
            var et = t.GetElementType()!;
            var items = v.EnumerateArray().Select(x => Convert(x, et, null)).Where(x => x.Item1).Select(x => x.Item2).ToList();
            var arr = Array.CreateInstance(et, items.Count);
            for (var i = 0; i < items.Count; i++) arr.SetValue(items[i], i);
            return (true, arr);
        }
        if (typeof(IList).IsAssignableFrom(t) && t.IsGenericType && v.ValueKind == JsonValueKind.Array)
        {
            var list = (IList)Activator.CreateInstance(t)!;
            foreach (var x in v.EnumerateArray()) if (Convert(x, t.GetGenericArguments()[0], null) is (true, var item)) list.Add(item);
            return (true, list);
        }
        if (v.ValueKind != JsonValueKind.Object)
            return typeof(UnityEngine.Object).IsAssignableFrom(t) && v.ValueKind == JsonValueKind.String && Asset(v.GetString()!, t) is { } o
                ? (true, o) : (false, null);
        if (v.TryGetProperty("$type", out _)) return (true, Create(v, t));
        var target = current ?? (t.IsValueType ? Activator.CreateInstance(t) : Proxy.Create(t));
        if (target == null) return (false, null);
        Populate(target, v);
        return (true, target);
    }

    static readonly Dictionary<string, JsonElement> assets = new();
    static readonly Dictionary<string, UnityEngine.Object> made = new();
    static JsonDocument? assetDoc;

    /// Asset definitions that entities.json references by name only: every `$type` + `$name` object in
    /// `path` (loot.json: LootSpawn trees).
    public static void LoadAssets(string path)
    {
        if (!File.Exists(path)) return;
        assetDoc = JsonDocument.Parse(File.ReadAllBytes(path));
        Index(assetDoc.RootElement);
    }

    static void Index(JsonElement e)
    {
        if (e.ValueKind == JsonValueKind.Array) { foreach (var x in e.EnumerateArray()) Index(x); return; }
        if (e.ValueKind != JsonValueKind.Object) return;
        if (e.TryGetProperty("$type", out var t) && e.TryGetProperty("$name", out var n)) assets.TryAdd($"{t.GetString()}:{n.GetString()}", e);
        foreach (var p in e.EnumerateObject()) Index(p.Value);
    }

    /// A "Type:name" asset reference: one shared object per asset, as Unity loads it; populated when an
    /// asset file defines it, else an unpopulated proxy carrying the name.
    static UnityEngine.Object? Asset(string s, Type t)
    {
        if (made.TryGetValue(s, out var o)) return o;
        if (assets.TryGetValue(s, out var e)) o = Create(e, t) as UnityEngine.Object;
        else if (Proxy.Create(t) is UnityEngine.Object p) { p.name = s[(s.IndexOf(':') + 1)..]; o = p; }
        if (o != null) made[s] = o;
        return o;
    }
}
