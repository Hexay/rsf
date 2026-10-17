namespace Rsre;

/// <summary><c>rsre diff</c>: methods added, removed or changed between two snapshotted builds.</summary>
internal static class IndexDiff
{
    internal sealed record Result(List<MethodEntry> Added, List<MethodEntry> Removed, List<(MethodEntry Old, MethodEntry New)> Changed);

    /// <summary>Generated methods are folded into their owners' hashes (IlHasher), so they are excluded unless asked for.</summary>
    public static Result Compute(BuildIndex oldIdx, BuildIndex newIdx, string? typePrefix, bool includeGenerated)
    {
        bool Keep(MethodEntry m) => (includeGenerated || !m.Generated) && (typePrefix is null || m.Type.StartsWith(typePrefix, StringComparison.Ordinal));
        var before = oldIdx.Methods.Where(Keep).ToDictionary(m => m.Assembly + "|" + m.Key);
        var after = newIdx.Methods.Where(Keep).ToDictionary(m => m.Assembly + "|" + m.Key);

        var added = after.Where(kv => !before.ContainsKey(kv.Key)).Select(kv => kv.Value).ToList();
        var removed = before.Where(kv => !after.ContainsKey(kv.Key)).Select(kv => kv.Value).ToList();
        var changed = after.Where(kv => before.TryGetValue(kv.Key, out var o) && o.Hash != kv.Value.Hash)
            .Select(kv => (before[kv.Key], kv.Value)).ToList();
        return new Result(added, removed, changed);
    }

    public static int Print(Result r, string oldBuild, string newBuild, bool listAll)
    {
        Console.WriteLine($"{oldBuild} -> {newBuild}: {r.Changed.Count} changed, {r.Added.Count} added, {r.Removed.Count} removed");
        PrintGroup("changed", r.Changed.Select(c => c.New), listAll);
        PrintGroup("added", r.Added, listAll);
        PrintGroup("removed", r.Removed, listAll);
        return 0;
    }

    /// <summary>Per type, most-affected first; full method keys only with --list.</summary>
    private static void PrintGroup(string label, IEnumerable<MethodEntry> entries, bool listAll)
    {
        var byType = entries.GroupBy(e => e.Type).OrderByDescending(g => g.Count()).ThenBy(g => g.Key, StringComparer.Ordinal).ToList();
        if (byType.Count == 0) return;
        Console.WriteLine($"\n[{label}] {byType.Count} types");
        foreach (var g in byType)
        {
            Console.WriteLine($"  {g.Count(),4}  {g.Key}");
            if (listAll)
                foreach (var m in g.OrderBy(m => m.Key, StringComparer.Ordinal)) Console.WriteLine("          " + m.Key);
        }
    }
}
