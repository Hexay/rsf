namespace Modscan;

public sealed record Ranked(string Key, int Plugins, int Refs, string? Note = null);

public sealed class Summary
{
    public int OxidePlugins { get; set; }
    public Dictionary<string, List<Ranked>> Types { get; set; } = [];
    public Dictionary<string, List<Ranked>> Members { get; set; } = [];
    public List<Ranked> Hooks { get; set; } = [];
    public List<Curve> Curves { get; set; } = [];
    public List<Ranked> FieldWrites { get; set; } = [];
    public List<Ranked> PropertySets { get; set; } = [];
    public List<Ranked> RefOutFields { get; set; } = [];
    public List<Ranked> Inaccessible { get; set; } = [];
    public List<Ranked> ReflectionTargets { get; set; } = [];
    public Dictionary<string, int> Counts { get; set; } = [];
    public HarmonySummary Harmony { get; set; } = new();
}

public static partial class Report
{
    static readonly Layer[] ApiLayers = [Layer.Game, Layer.Unity, Layer.Oxide, Layer.Bcl, Layer.Lib];

    public static Summary Summarize(List<ModRecord> mods, HookCatalog hooks)
    {
        var ox = mods.Where(m => m.Group == "oxide").ToList();
        var s = new Summary { OxidePlugins = ox.Count };
        foreach (var layer in ApiLayers)
        {
            s.Types[layer.ToString()] = Rank(ox, m => TypesOf(m, layer));
            s.Members[layer.ToString()] = Rank(ox, m => m.Uses.Where(u => u.Value.Layer == layer && u.Value.Kind != "type").Select(u => (u.Key, u.Value.Refs)));
        }
        s.Hooks = Rank(ox, m => m.Hooks.Select(h => (h.Name, 1)))
            .Select(r => r with { Note = hooks.Hooks.TryGetValue(r.Key, out var h) ? $"{h.Category}|{h.Sites.Count}" : null }).ToList();

        HashSet<string> Items(ModRecord m, params Layer[] ls) =>
            m.Uses.Where(u => ls.Contains(u.Value.Layer)).Select(u => u.Key).ToHashSet(StringComparer.Ordinal);
        HashSet<string> MembersOnly(ModRecord m, Layer l) =>
            m.Uses.Where(u => u.Value.Layer == l && u.Value.Kind != "type").Select(u => u.Key).ToHashSet(StringComparer.Ordinal);
        Curve C(string name, Func<ModRecord, HashSet<string>> f) => Coverage.Build(name, ox.Select(m => (m.Name, f(m))).ToList());
        s.Curves =
        [
            C("game items (types + members)", m => Items(m, Layer.Game)),
            C("game members", m => MembersOnly(m, Layer.Game)),
            C("game members with behaviour (no enum values/consts)", m => m.Uses
                .Where(u => u.Value.Layer == Layer.Game && u.Value.Kind is not ("type" or "enum" or "const"))
                .Select(u => u.Key).ToHashSet(StringComparer.Ordinal)),
            C("game types", m => TypesOf(m, Layer.Game).Select(t => t.Item1).ToHashSet()),
            C("unity items", m => Items(m, Layer.Unity)),
            C("oxide items", m => Items(m, Layer.Oxide)),
            C("hooks", m => m.Hooks.Select(h => h.Name).ToHashSet()),
            C("game + unity + oxide items", m => Items(m, Layer.Game, Layer.Unity, Layer.Oxide)),
        ];

        IEnumerable<(string, int)> Where(ModRecord m, Func<Use, int> f, params Layer[] ls) =>
            m.Uses.Where(u => ls.Contains(u.Value.Layer) && f(u.Value) > 0).Select(u => (u.Key, f(u.Value)));
        s.FieldWrites = Rank(ox, m => Where(m, u => u.FieldWrites, Layer.Game));
        s.PropertySets = Rank(ox, m => Where(m, u => u.PropertySets, Layer.Game, Layer.Unity));
        s.RefOutFields = Rank(ox, m => Where(m, u => u.Kind == "field" ? u.RefOut : 0, Layer.Game, Layer.Unity));
        s.Inaccessible = Rank(ox, m => Where(m, u => u.Inaccessible ? u.Refs : 0, Layer.Game, Layer.Unity));
        s.ReflectionTargets = Rank(ox, m => m.Reflection.Where(r => r.TargetLayer is Layer.Game or Layer.Unity && r.Target != null)
            .Select(r => (r.Target!, 1)));

        int Any(Func<ModRecord, bool> f) => ox.Count(f);
        s.Counts = new()
        {
            ["plugins"] = ox.Count,
            ["plugins_with_errors"] = Any(m => m.Errors > 0),
            ["game_field_write_plugins"] = Any(m => m.Uses.Values.Any(u => u.Layer == Layer.Game && u.FieldWrites > 0)),
            ["game_field_write_sites"] = ox.Sum(m => m.Uses.Values.Where(u => u.Layer == Layer.Game).Sum(u => u.FieldWrites)),
            ["game_field_read_or_write_plugins"] = Any(m => m.Uses.Values.Any(u => u.Layer == Layer.Game && u.Kind == "field")),
            ["refout_field_plugins"] = Any(m => m.Uses.Values.Any(u => u.Layer is Layer.Game or Layer.Unity && u.Kind == "field" && u.RefOut > 0)),
            ["reflection_plugins"] = Any(m => m.Reflection.Count > 0),
            ["reflection_on_game_plugins"] = Any(m => m.Reflection.Any(r => r.TargetLayer == Layer.Game)),
            ["nonpublic_flag_plugins"] = Any(m => m.NonPublicFlags > 0),
            ["inaccessible_member_plugins"] = Any(m => m.Uses.Values.Any(u => u.Inaccessible && u.Layer == Layer.Game)),
            ["harmony_using_plugins"] = Any(m => m.Patches.Count > 0),
            ["distinct_game_items"] = ox.SelectMany(m => m.Uses.Where(u => u.Value.Layer == Layer.Game).Select(u => u.Key)).Distinct().Count(),
            ["distinct_unity_items"] = ox.SelectMany(m => m.Uses.Where(u => u.Value.Layer == Layer.Unity).Select(u => u.Key)).Distinct().Count(),
            ["distinct_oxide_items"] = ox.SelectMany(m => m.Uses.Where(u => u.Value.Layer == Layer.Oxide).Select(u => u.Key)).Distinct().Count(),
            ["distinct_bcl_items"] = ox.SelectMany(m => m.Uses.Where(u => u.Value.Layer == Layer.Bcl).Select(u => u.Key)).Distinct().Count(),
            ["distinct_hooks"] = ox.SelectMany(m => m.Hooks.Select(h => h.Name)).Distinct().Count(),
            ["catalog_hooks"] = hooks.Hooks.Count,
            ["loc_total"] = ox.Sum(m => m.Loc),
        };
        foreach (var g in ox.SelectMany(m => m.Uses.Where(u => u.Value.Layer == Layer.Game)).DistinctBy(u => u.Key).GroupBy(u => u.Value.Kind))
            s.Counts[$"distinct_game_{g.Key}"] = g.Count();
        s.Harmony = HarmonySummary.Build(mods);
        return s;
    }

    /// Types a mod depends on: referenced by name, or declaring a member it uses.
    static IEnumerable<(string, int)> TypesOf(ModRecord m, Layer layer) =>
        m.Uses.Where(u => u.Value.Layer == layer)
            .GroupBy(u => Layers.TypeOfKey(u.Key))
            .Select(g => (g.Key, g.Sum(u => u.Value.Refs)));

    static List<Ranked> Rank(IEnumerable<ModRecord> mods, Func<ModRecord, IEnumerable<(string, int)>> f) =>
        mods.SelectMany(m => f(m).GroupBy(x => x.Item1).Select(g => (Key: g.Key, Refs: g.Sum(x => x.Item2))))
            .GroupBy(x => x.Key)
            .Select(g => new Ranked(g.Key, g.Count(), g.Sum(x => x.Refs)))
            .OrderByDescending(r => r.Plugins).ThenByDescending(r => r.Refs).ThenBy(r => r.Key, StringComparer.Ordinal)
            .ToList();
}
