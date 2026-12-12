namespace Rsre;

internal sealed record LedgerTag(string Where, string Tag, string? Hint, string Kind, string[] Keys, string? Error);
internal sealed record Coverage(string Name, int Ported, int Total);
internal sealed record ChangedPort(string Key, string OldHash, string NewHash, string[] Tags);
internal sealed record RemovedPort(string Tag, string Where, string[] OldKeys);

internal sealed record LedgerReport(
    string Build, string? Since, int TagsFound, int Resolved, int Unresolved, int PortedMethods, int TotalMethods,
    List<LedgerTag> Tags, List<Coverage> Namespaces, List<Coverage> Types, List<ChangedPort>? Changed, List<RemovedPort>? Removed);

/// <summary><c>rsre ledger</c>: port tags joined with a build's method index. Rules: README.md § Port ledger.</summary>
internal static class Ledger
{
    private static readonly System.Text.Json.JsonSerializerOptions Json = new() { WriteIndented = true };

    /// <summary>Prints the report, writes it to <paramref name="reportPath"/> (default <c>&lt;repo&gt;/out/ledger/&lt;build&gt;.json</c>); non-zero on any unresolved tag.</summary>
    public static int Run(BuildIndex build, BuildIndex? since, string repo, bool listTypes, string? reportPath = null, BuildIndex? client = null)
    {
        var report = Compute(build, PortTags.Scan(repo), since, client);
        Print(report, listTypes);
        var path = reportPath ?? Path.Combine(repo, "out", "ledger", build.Build + ".json");
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        File.WriteAllText(path, System.Text.Json.JsonSerializer.Serialize(report, Json));
        Console.WriteLine($"\n-> {path}");
        return report.Unresolved > 0 ? 1 : 0;
    }

    /// <summary><paramref name="client"/> only resolves tags <paramref name="build"/> can't; its methods count toward no coverage (README.md § Client assemblies).</summary>
    public static LedgerReport Compute(BuildIndex build, IReadOnlyList<PortTag> tags, BuildIndex? since, BuildIndex? client = null)
    {
        var resolver = new TagResolver(build);
        var clientResolver = client is null ? null : new TagResolver(client);
        var resolutions = tags.Select(t => resolver.Resolve(t) is var r && !r.Ok && clientResolver?.Resolve(t) is { Ok: true } c ? c : r).ToList();
        var covered = build.Assemblies.ToHashSet();

        var ported = new Dictionary<string, (MethodEntry Entry, List<string> Tags)>();
        foreach (var r in resolutions.Where(r => r.Ok))
        foreach (var m in r.Methods.Where(m => !m.Generated && covered.Contains(m.Assembly)))
        {
            var id = Id(m);
            if (!ported.TryGetValue(id, out var p)) ported[id] = p = (m, new List<string>());
            p.Tags.Add(r.Tag.Where);
        }

        var all = build.Methods.Where(m => !m.Generated).ToList();
        var portedTypes = ported.Values.Select(p => p.Entry.Type).ToHashSet();
        var types = all.Where(m => portedTypes.Contains(m.Type)).GroupBy(m => m.Type)
            .Select(g => new Coverage(g.Key, g.Count(m => ported.ContainsKey(Id(m))), g.Count()))
            .OrderBy(c => c.Name, StringComparer.Ordinal).ToList();
        var portedNs = portedTypes.Select(Namespace).ToHashSet();
        var namespaces = all.GroupBy(m => Namespace(m.Type)).Where(g => portedNs.Contains(g.Key))
            .Select(g => new Coverage(g.Key, g.Count(m => ported.ContainsKey(Id(m))), g.Count()))
            .OrderBy(c => c.Name, StringComparer.Ordinal).ToList();

        List<ChangedPort>? changed = null;
        List<RemovedPort>? removed = null;
        if (since is not null)
        {
            var old = since.Methods.ToDictionary(Id);
            changed = ported.Values.Where(p => old.TryGetValue(Id(p.Entry), out var o) && o.Hash != p.Entry.Hash)
                .Select(p => new ChangedPort(p.Entry.Key, old[Id(p.Entry)].Hash, p.Entry.Hash, p.Tags.ToArray()))
                .OrderBy(c => c.Key, StringComparer.Ordinal).ToList();
            var oldResolver = new TagResolver(since);
            removed = resolutions.Where(r => !r.Ok).Select(r => oldResolver.Resolve(r.Tag)).Where(r => r.Ok)
                .Select(r => new RemovedPort(r.Tag.Tag, r.Tag.Where, r.Methods.Select(m => m.Key).ToArray())).ToList();
        }

        var rows = resolutions.Select(r => new LedgerTag(r.Tag.Where, r.Tag.Tag, r.Tag.Hint is null ? null : string.Join(",", r.Tag.Hint),
            r.Kind, r.Methods.Select(m => m.Key).ToArray(), r.Error)).ToList();
        return new LedgerReport(build.Build, since?.Build, tags.Count, resolutions.Count(r => r.Ok), resolutions.Count(r => !r.Ok),
            ported.Count, all.Count, rows, namespaces, types, changed, removed);
    }

    public static void Print(LedgerReport r, bool listTypes)
    {
        Console.WriteLine($"ledger {r.Build}{(r.Since is null ? "" : " since " + r.Since)}: {r.TagsFound} tags, {r.Resolved} resolved, {r.Unresolved} unresolved");
        var touched = r.Types.Sum(t => t.Total);
        Console.WriteLine($"ported: {r.PortedMethods} distinct methods of {r.TotalMethods} non-generated ({Pct(r.PortedMethods, r.TotalMethods)}); " +
                          $"{r.PortedMethods}/{touched} ({Pct(r.PortedMethods, touched)}) of the {r.Types.Count} types touched");

        Section("unresolved", r.Tags.Where(t => t.Error is not null).Select(t => $"{t.Where}  {t.Tag}{Hint(t)}  -- {t.Error}"));
        Section("namespaces (ported/total)", r.Namespaces.Select(c => $"{c.Ported,5}/{c.Total,-6} {c.Name}"));
        if (listTypes) Section("types (ported/total)", r.Types.Select(c => $"{c.Ported,5}/{c.Total,-6} {c.Name}"));
        if (r.Changed is not null)
            Section($"ported methods changed since {r.Since}: re-check", r.Changed.Select(c => $"{c.Key}\n      {string.Join(" ", c.Tags)}"), always: true);
        if (r.Removed is not null)
            Section($"ported methods removed since {r.Since}", r.Removed.Select(c => $"{c.Where}  {c.Tag}  (was {string.Join(" | ", c.OldKeys)})"), always: true);
    }

    private static void Section(string title, IEnumerable<string> lines, bool always = false)
    {
        var list = lines.ToList();
        if (list.Count == 0 && !always) return;
        Console.WriteLine($"\n[{title}] {list.Count}");
        foreach (var l in list) Console.WriteLine("  " + l);
    }

    private static string Hint(LedgerTag t) => t.Hint is null ? "" : "(" + t.Hint + ")";

    private static string Pct(int n, int d) => d == 0 ? "-" : (100.0 * n / d).ToString("0.00", System.Globalization.CultureInfo.InvariantCulture) + "%";

    private static string Id(MethodEntry m) => m.Assembly + "|" + m.Key;

    /// <summary>Namespace of the outermost type; Facepunch's gameplay code is mostly <c>(global)</c>.</summary>
    public static string Namespace(string type)
    {
        var outer = type.Split('/')[0];
        var dot = outer.LastIndexOf('.');
        return dot < 0 ? "(global)" : outer[..dot];
    }
}
