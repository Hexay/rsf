namespace Modscan;

public sealed record HarmonyGroup(
    string Group, int Mods, int ModsWithPatches, int PrefixPostfixOnly, int Patches,
    Dictionary<string, int> Kinds, int SkippingPrefixes, int ResultWrites, int RefArgPatches,
    int PrivateFieldPatches, int DynamicTargets, int MissingTargets, Dictionary<string, int> TargetLayers);

public sealed class HarmonySummary
{
    public List<HarmonyGroup> Groups { get; set; } = [];
    public List<Ranked> Targets { get; set; } = [];
    public List<Ranked> GameTypes { get; set; } = [];
    public List<string> TranspilerMods { get; set; } = [];
    public List<string> MissingTargets { get; set; } = [];

    static readonly HashSet<string> PrefixPostfix = ["Prefix", "Postfix"];

    public static HarmonySummary Build(List<ModRecord> mods)
    {
        var patched = mods.Where(m => m.Patches.Count > 0).ToList();
        var s = new HarmonySummary();
        foreach (var g in new[] { "vanilla", "oxidehosted", "oxide" })
            s.Groups.Add(Group(g, mods.Where(m => m.Group == g).ToList()));
        s.Groups.Add(Group("all patching mods", patched));
        s.Targets = patched.SelectMany(m => m.Patches.Select(p => (m.Name, p.Target, p.Kind)))
            .GroupBy(x => x.Target)
            .Select(g => new Ranked(g.Key, g.Select(x => x.Name).Distinct().Count(), g.Count(),
                string.Join("/", g.Select(x => x.Kind).Distinct().Order())))
            .OrderByDescending(r => r.Plugins).ThenByDescending(r => r.Refs).ThenBy(r => r.Key).ToList();
        var harmonyMods = mods.Where(m => m.Group != "oxide").ToList();
        s.GameTypes = harmonyMods
            .SelectMany(m => m.Uses.Where(u => u.Value.Layer == Layer.Game).Select(u => (m.Name, Type: Layers.TypeOfKey(u.Key), u.Value.Refs)))
            .GroupBy(x => x.Type)
            .Select(g => new Ranked(g.Key, g.Select(x => x.Name).Distinct().Count(), g.Sum(x => x.Refs)))
            .OrderByDescending(r => r.Plugins).ThenByDescending(r => r.Refs).ToList();
        s.TranspilerMods = patched.Where(m => m.Patches.Any(p => p.Kind == "Transpiler")).Select(m => $"{m.Group}/{m.Name}").ToList();
        s.MissingTargets = patched.SelectMany(m => m.Patches.Where(p => !p.TargetExists && !p.Target.StartsWith('<'))
            .Select(p => $"{m.Name}: {p.Target}")).Distinct().ToList();
        return s;
    }

    static HarmonyGroup Group(string name, List<ModRecord> mods)
    {
        var withPatches = mods.Where(m => m.Patches.Count > 0).ToList();
        var all = withPatches.SelectMany(m => m.Patches).ToList();
        return new HarmonyGroup(
            name, mods.Count, withPatches.Count,
            withPatches.Count(m => m.Patches.All(p => PrefixPostfix.Contains(p.Kind))),
            all.Count,
            all.GroupBy(p => p.Kind).ToDictionary(g => g.Key, g => g.Count()),
            all.Count(p => p.PrefixSkips), all.Count(p => p.UsesResult), all.Count(p => p.RefArgs),
            all.Count(p => p.PrivateFieldInjections > 0), all.Count(p => p.Target.StartsWith('<')),
            all.Count(p => !p.TargetExists && !p.Target.StartsWith('<')),
            all.GroupBy(p => p.TargetLayer?.ToString() ?? "unresolved").ToDictionary(g => g.Key, g => g.Count()));
    }
}
