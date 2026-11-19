using System.Text.Json;

namespace Rsre.Packet;

/// <summary><c>rsre queue &lt;build&gt; [&lt;system|Type.Method&gt;] [--ready] [--top n]</c> (README § queue).</summary>
internal static class QueueCommand
{
    private const int DefaultTop = 50;

    public static int Run(BuildIndex index, string buildDir, string repo, Options opts)
    {
        var what = opts.PositionalOrNull(1);
        var ready = opts.Flag("--ready");
        if (what is null && !ready) throw new ArgumentException("queue <build> <system|Type.Method> [--ready], or --ready alone for every system");
        var cfg = SystemsConfig.Load(opts.Value("--systems") ?? Path.Combine(repo, "data", "systems.toml"));
        var calls = Census(opts.Value("--census") ?? Path.Combine(repo, "out", "census", index.Build + ".json"), index.Build);
        using var build = LoadedBuild.Open(index);
        var builder = new PacketBuilder(index, build, cfg, repo, buildDir);
        var planner = new QueuePlanner(build, builder, cfg, calls, new DecompLines(buildDir));

        Closure Close(string name) =>
            cfg.Systems.FirstOrDefault(s => s.Name == name) is { } sys ? builder.Close(sys) : builder.CloseMethod(name).Closure;

        if (what is not null && !ready)
        {
            var q = planner.Plan(Close(what));
            Console.WriteLine($"queue {what} (build {index.Build}): {q.Sum(e => e.Members.Length)} unported methods in {q.Count} steps, " +
                              $"{q.Count(e => e.Step.Ready)} ready; callees first");
            Console.WriteLine("step lvl ready lines waits         calls  owner        method  decomp");
            foreach (var (e, i) in q.Select((e, i) => (e, i + 1)))
            foreach (var m in e.Members)
                Console.WriteLine($"{i,4} {e.Step.Level,3} {(e.Step.Ready ? "ready" : ""),5} {Row(e, m)}");
            return 0;
        }

        var top = int.TryParse(opts.Value("--top"), out var t) ? t : DefaultTop;
        var names = what is null ? cfg.Systems.Select(s => s.Name).ToList() : [what];
        var rows = names
            .SelectMany(n => planner.Plan(Close(n)).Where(e => e.Step.Ready))
            .GroupBy(e => e.Members[0].Key)
            .Select(g => g.MaxBy(e => e.Step.Waits)!)
            .OrderByDescending(e => e.Step.Waits).ThenByDescending(e => e.Members.Max(m => m.Calls))
            .ThenBy(e => e.Members[0].Key, StringComparer.Ordinal)
            .ToList();
        Console.WriteLine($"ready (build {index.Build}): {rows.Count} steps whose callees are all ported, by waiting ported callers; top {Math.Min(top, rows.Count)}");
        Console.WriteLine("   # lines waits         calls  owner        method  decomp");
        foreach (var (e, i) in rows.Take(top).Select((e, i) => (e, i + 1)))
        foreach (var m in e.Members)
            Console.WriteLine($"{i,4} {Row(e, m)}");
        return 0;
    }

    /// <summary>owner = the census system of the method (README § census), <c>-</c> for shared helpers.</summary>
    private static string Row(QueueEntry e, QueueMethod m) =>
        $"{m.Lines?.ToString() ?? "?",5} {e.Step.Waits,5} {m.Calls,13:N0}  {m.Owner,-12} {m.Name}" +
        $"{(e.Members.Length > 1 ? $" [cycle of {e.Members.Length}]" : "")}  {m.Decomp}";

    /// <summary>out/census/&lt;build&gt;.json (README § census) by method key.</summary>
    private static Dictionary<string, CensusMethod> Census(string path, string build)
    {
        if (!File.Exists(path)) throw new IOException($"{path}: no census for build {build} (README § census)");
        var r = JsonSerializer.Deserialize<CensusReport>(File.ReadAllText(path)) ?? throw new InvalidDataException("empty census " + path);
        if (r.Build != build) throw new InvalidOperationException($"{path}: census is for build {r.Build}, not {build}");
        return r.Methods.ToDictionary(m => m.Key);
    }
}
