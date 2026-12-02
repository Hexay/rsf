using System.Text.Json;
using Rsf.Standin;

namespace RsfHost;

/// Game data the stand-in serves as plain objects, read from the truth dump (`rsf.truth`, the
/// server's `+rsf.truth`): item definitions (items.json) and the StringPool (stringpool.json).
static class TruthData
{
    /// `world` = the server's map as `<size>.<seed>` (`rsf.world`): picks its monument list.
    public static void Load(string dir, string? world)
    {
        if (!Directory.Exists(dir)) { Host.Warn($"no truth dir {dir}: ItemManager and StringPool stay empty"); return; }
        LoadStringPool(Path.Combine(dir, "stringpool.json"));
        TruthObjects.LoadAssets(Path.Combine(dir, "loot.json"));
        Prefabs.Load(dir);
        try { Monuments.Load(dir, world); }
        catch (Exception e) { Host.Warn($"monuments.{world}.json: {e.Message}"); }
        LoadItems(Path.Combine(dir, "items.json"));
        TruthObjects.ResolveItems();
        LoadBlueprints(Path.Combine(dir, "blueprints.json"));
        ServerConvars.Load(Path.Combine(dir, "convars.json"));
        LoadSkyWorld(Path.Combine(dir, "tod.json"));
        LoadWeather(Path.Combine(dir, "weather.json"));
        try { Skinnables.Load(Path.Combine(dir, "skinnables.json")); }
        catch (Exception e) { Host.Warn($"skinnables.json: {e.Message}"); }
    }

    /// TOD_Sky.World as the server scene's sky has it (WorldSync.Sky); vanilla's defaults without truth.
    public static TOD_WorldParameters SkyWorld = new();

    static void LoadSkyWorld(string path)
    {
        if (!File.Exists(path)) return;
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        var r = doc.RootElement;
        float F(string k) => BitConverter.UInt32BitsToSingle(Convert.ToUInt32(r.GetProperty(k).GetString(), 16));
        SkyWorld = new TOD_WorldParameters { Latitude = F("latitude"), Longitude = F("longitude"), UTC = F("utc") };
    }

    /// Climate.Weather as the server's Climate prefab has it (weather.json chances); vanilla's defaults without truth.
    public static Climate.WeatherParameters Weather = new();

    static void LoadWeather(string path)
    {
        if (!File.Exists(path)) return;
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        var c = doc.RootElement.GetProperty("chances").EnumerateArray()
            .Select(e => BitConverter.UInt32BitsToSingle(Convert.ToUInt32(e.GetString(), 16))).ToArray();
        // Order: tools/truth WeatherDump.cs.
        Weather = new Climate.WeatherParameters
        {
            ClearChance = c[0], DustChance = c[1], FogChance = c[2], OvercastChance = c[3], StormChance = c[4], RainChance = c[5],
        };
        static float Hex(JsonElement e) => BitConverter.UInt32BitsToSingle(Convert.ToUInt32(e.GetString(), 16));
        // Null entries skipped, as rsf_io::climate::Presets (the server's pick indices count without them).
        WeatherPresets = doc.RootElement.GetProperty("presets").EnumerateArray()
            .Where(p => p.ValueKind == JsonValueKind.Object && p.TryGetProperty("type", out var t) && t.ValueKind == JsonValueKind.Number)
            .Select(p => (p.GetProperty("name").GetString() ?? "", p.GetProperty("type").GetInt32(),
                new[] { "wind", "rain", "thunder", "rainbow", "fogginess", "coverage" }.Select(k => Hex(p.GetProperty(k))).ToArray()))
            .ToList();
    }

    /// weather.json's presets: name, WeatherPresetType, then rsf_plugins::WeatherInfo's state order.
    public static List<(string Name, int Type, float[] V)> WeatherPresets = [];

    /// ItemManager.bpList and each definition's ItemBlueprint component (ItemDefinition.Blueprint).
    static void LoadBlueprints(string path)
    {
        if (!File.Exists(path)) return;
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        var root = doc.RootElement;
        var list = Attach(root.GetProperty("blueprints"));
        // Non-craftable ones (repair, recycle) are components only, not in bpList.
        var all = root.TryGetProperty("itemBlueprints", out var other) ? list.Concat(Attach(other)).ToList() : list;
        ItemManager.bpList = list;
        ItemManager.defaultBlueprints = root.TryGetProperty("defaultBlueprints", out var d) && d.ValueKind == JsonValueKind.Array
            ? d.EnumerateArray().Select(x => x.GetInt32()).ToArray() : Array.Empty<int>();
        IndexBlueprints(list, all);
    }

    static List<ItemBlueprint> Attach(JsonElement array)
    {
        var list = new List<ItemBlueprint>();
        foreach (var e in array.EnumerateArray())
        {
            if (ItemManager.FindItemDefinition(e.GetProperty("$itemid").GetInt32()) is not { } def) continue;
            if (def.gameObject.GetComponent<ItemBlueprint>() != null) continue;
            if (TruthObjects.Create(e, typeof(ItemBlueprint)) is not ItemBlueprint bp) continue;
            bp._targetItem = def;
            def.gameObject.Attach(bp);
            list.Add(bp);
        }
        return list;
    }

    /// ItemManager.Initialize's lookups past itemList (Initialize itself returns once itemList is set).
    static void IndexBlueprints(List<ItemBlueprint> list, List<ItemBlueprint> all)
    {
        ItemManager.itemToBlueprint = all.ToDictionary(b => b.targetItem);
        ItemManager.blueprintBaseDef = ItemManager.FindItemDefinition("blueprintbase");
        ItemManager.redirectPerItem = ItemManager.GetItemDefinitions().Where(d => d.isRedirectOf != null).GroupBy(d => d.isRedirectOf).ToDictionary(g => g.Key, g => g.ToList());
        ItemManager.ingredientToBlueprints = list.SelectMany(b => (b.ingredients ?? new()).Where(i => i.itemDef != null).Select(i => (i.itemDef, b)))
            .GroupBy(p => p.itemDef).ToDictionary(g => g.Key, g => g.Select(p => p.b).ToList());
    }

    static void LoadItems(string path)
    {
        if (!File.Exists(path)) return;
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        var list = new List<ItemDefinition>();
        foreach (var e in doc.RootElement.EnumerateArray())
        {
            var d = new ItemDefinition(default(Chain))
            {
                itemid = e.GetProperty("itemid").GetInt32(),
                shortname = e.GetProperty("shortname").GetString() ?? "",
                displayName = Phrase(e, "displayName"),
                displayDescription = Phrase(e, "displayDescription"),
                stackable = e.TryGetProperty("stackable", out var s) ? s.GetInt32() : 1,
                maxDraggable = e.TryGetProperty("maxDraggable", out var m) ? m.GetInt32() : 0,
                hidden = e.TryGetProperty("hidden", out var h) && h.GetBoolean(),
            };
            if (e.TryGetProperty("category", out var c) && Enum.TryParse<ItemCategory>(c.GetString(), out var cat)) d.category = cat;
            d.name = d.shortname + ".item";
            Prefabs.AttachItemMods(d, e);
            // ItemDefinition.Initialize's; Item.OnChanged/Remove walk it.
            d.itemMods = d.gameObject.GetComponents<ItemMod>();
            list.Add(d);
        }
        ItemManager.itemList = list;
        ItemManager.itemDictionary = list.ToDictionary(d => d.itemid);
        ItemManager.itemDictionaryByName = list.GroupBy(d => d.shortname).ToDictionary(g => g.Key, g => g.First());
    }

    static Translate.Phrase Phrase(JsonElement e, string key)
    {
        var text = e.TryGetProperty(key, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : "";
        return new Translate.Phrase(default(Chain)) { token = key, english = text ?? "" };
    }

    static void LoadStringPool(string path)
    {
        if (!File.Exists(path)) return;
        using var doc = JsonDocument.Parse(File.ReadAllBytes(path));
        var toString = new Dictionary<uint, string>();
        var toNumber = new Dictionary<string, uint>(StringComparer.OrdinalIgnoreCase);
        foreach (var pair in doc.RootElement.GetProperty("byId").EnumerateArray())
        {
            var (id, s) = (pair[0].GetUInt32(), pair[1].GetString() ?? "");
            toString[id] = s;
            toNumber[s] = id;
        }
        StringPool.toString = toString;
        StringPool.toNumber = toNumber;
        StringPool.initialized = true;
    }
}
