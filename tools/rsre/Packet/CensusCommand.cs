using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Mono.Cecil;

namespace Rsre.Packet;

internal sealed record CensusMethod(string Key, string Name, long Calls, long FoldedCalls, long Total, string Status, string[] Ours, string[] Pins, string[] Systems);

internal sealed record CensusOverhead(double WallS, double CpuS, long Calls, double BenchPlainNs, double BenchPatchedNs, double CoreFraction, double PatchS, int Patched, int Failed, int Skipped);

internal sealed record CensusReport(string Build, string Raw, CensusOverhead Overhead, Dictionary<string, int[]> SystemTotals, List<CensusMethod> Methods);

/// <summary>
/// <c>rsre census &lt;build&gt; &lt;census.json&gt;</c>: the tap's per-token counts (CensusTap.cs) joined with
/// the index, the port ledger and the systems' closures → out/census/&lt;build&gt;.json + .md (README § census).
/// </summary>
internal static class CensusCommand
{
    private const int TopPerSystem = 40;
    private const int TopOther = 80;
    private const string NoSystem = "(no system: shared helpers and the rest)";
    private static readonly JsonSerializerOptions Json = new() { WriteIndented = true };

    public static int Run(BuildIndex index, string buildDir, string repo, Options opts)
    {
        var rawPath = opts.Positional(1);
        var raw = JsonNode.Parse(File.ReadAllText(rawPath))!.AsObject();
        var cfg = SystemsConfig.Load(opts.Value("--systems") ?? Path.Combine(repo, "data", "systems.toml"));
        using var build = LoadedBuild.Open(index);
        var game = build.Methods.Where(m => m.Module.Assembly.Name.Name == Closure.GameAssembly).ToList();
        var mvid = game[0].Module.Mvid.ToString();
        if (!string.Equals((string?)raw["mvid"], mvid, StringComparison.OrdinalIgnoreCase))
            throw new InvalidOperationException($"{rawPath}: mvid {raw["mvid"]} is not build {index.Build}'s Assembly-CSharp ({mvid})");

        var byToken = game.ToDictionary(m => m.MetadataToken.ToInt32());
        var own = new Dictionary<MethodDefinition, long>();
        var folded = new Dictionary<MethodDefinition, long>();
        foreach (var (token, value) in raw["counts"]!.AsObject())
        {
            if (!byToken.TryGetValue(int.Parse(token, CultureInfo.InvariantCulture), out var m)) continue;
            var n = value!.GetValue<long>();
            var owner = build.OwnerOf(m);
            var into = owner == m ? own : folded;
            into[owner] = into.GetValueOrDefault(owner) + n;
        }

        var builder = new PacketBuilder(index, build, cfg, repo, buildDir);
        var systemsOf = SystemsOf(cfg, builder);

        var methods = own.Keys.Union(folded.Keys).Select(m =>
        {
            var key = build.KeyOf(m);
            var ours = builder.Ported.GetValueOrDefault(key)?.ToArray() ?? [];
            var pins = builder.PinsOf(Closure.Dotted(build, m));
            var (c, f) = (own.GetValueOrDefault(m), folded.GetValueOrDefault(m));
            return new CensusMethod(key, Closure.Dotted(build, m), c, f, c + f,
                ours.Length > 0 ? "ported" : pins.Length > 0 ? "pinned" : "unported", ours, pins, systemsOf.GetValueOrDefault(m)?.ToArray() ?? []);
        }).OrderByDescending(m => m.Total).ThenBy(m => m.Key, StringComparer.Ordinal).ToList();

        var totals = cfg.Systems.ToDictionary(s => s.Name, s =>
        {
            var members = systemsOf.Where(kv => kv.Value.Contains(s.Name)).Select(kv => kv.Key).ToList();
            var called = methods.Where(m => m.Systems.Contains(s.Name)).ToList();
            return new[] { members.Count, called.Count, called.Count(m => m.Status == "unported"), members.Count(m => !builder.Ported.ContainsKey(build.KeyOf(m))) };
        });

        var report = new CensusReport(index.Build, rawPath, Overhead(raw), totals, methods);
        var dir = Path.Combine(repo, "out", "census");
        Directory.CreateDirectory(dir);
        File.WriteAllText(Path.Combine(dir, index.Build + ".json"), JsonSerializer.Serialize(report, Json));
        File.WriteAllText(Path.Combine(dir, index.Build + ".md"), Markdown(report, cfg));
        Console.WriteLine($"census {index.Build}: {methods.Count} methods called, {report.Overhead.Calls:N0} calls in {report.Overhead.WallS:F0} s; " +
                          $"counter ≈ {report.Overhead.CoreFraction:P2} of a core -> {Path.Combine(dir, index.Build + ".md")}");
        return 0;
    }

    /// <summary>
    /// A method belongs to the systems whose types declare it; otherwise to the one system whose closure
    /// reaches it (not as a shared stop). A helper several closures reach belongs to none.
    /// </summary>
    private static Dictionary<MethodDefinition, List<string>> SystemsOf(SystemsConfig cfg, PacketBuilder builder)
    {
        var owners = new Dictionary<MethodDefinition, List<string>>();
        var reached = new Dictionary<MethodDefinition, List<string>>();
        foreach (var sys in cfg.Systems)
        {
            var c = builder.Close(sys);
            foreach (var n in c.Nodes.Values.Where(n => n.Stop != "shared"))
            {
                var into = c.Types.Contains(n.Def.DeclaringType) ? owners : reached;
                if (!into.TryGetValue(n.Def, out var l)) into[n.Def] = l = new();
                l.Add(sys.Name);
            }
        }
        foreach (var (m, l) in reached.Where(kv => kv.Value.Count == 1)) owners.TryAdd(m, l);
        return owners;
    }

    private static CensusOverhead Overhead(JsonObject raw)
    {
        double D(string k) => raw[k]?.GetValue<double>() ?? 0;
        var bench = raw["bench_ns"]!.AsArray().Select(x => x!.GetValue<double>()).ToArray();
        var calls = raw["calls"]!.GetValue<long>();
        var wall = D("wall_s");
        return new CensusOverhead(wall, D("cpu_s"), calls, bench[0], bench[1],
            wall <= 0 ? 0 : calls * Math.Max(0, bench[1] - bench[0]) / (wall * 1e9),
            D("patch_ms") / 1000, raw["patched"]!.GetValue<int>(), raw["failed"]!.GetValue<int>(), raw["skipped"]!.GetValue<int>());
    }

    private static string Markdown(CensusReport r, SystemsConfig cfg)
    {
        var o = r.Overhead;
        var sb = new StringBuilder();
        sb.AppendLine($"# Vanilla call census, build {r.Build}").AppendLine()
          .AppendLine($"`rsre census {r.Build} {r.Raw}` (tools/rsre/README.md § census). Calls = entries counted at the method's head;")
          .AppendLine("+folded = its lambdas / iterator bodies. Status from `/// port:` tags and data/systems.toml pins.").AppendLine()
          .AppendLine($"- session: {o.WallS / 60:F0} min wall, {o.CpuS / 60:F1} min CPU, {o.Calls:N0} counted calls, {r.Methods.Count} methods called")
          .AppendLine($"- patched {o.Patched} methods in {o.PatchS:F0} s at boot ({o.Failed} failed, {o.Skipped} skipped: ctors, generics, abstract, extern)")
          .AppendLine($"- counter cost {o.BenchPlainNs:F2} → {o.BenchPatchedNs:F2} ns per call (bench) ⇒ ≈ {o.CoreFraction:P2} of one core over the session")
          .AppendLine().AppendLine("| system | methods | called | called unported | not ported |").AppendLine("|---|---|---|---|---|");
        foreach (var (name, t) in r.SystemTotals) sb.AppendLine($"| {name} | {t[0]} | {t[1]} | {t[2]} | {t[3]} |");

        foreach (var sys in cfg.Systems.Select(s => s.Name).Append(NoSystem))
        {
            var list = r.Methods.Where(m => m.Status == "unported" && (sys == NoSystem ? m.Systems.Length == 0 : m.Systems.Contains(sys))).ToList();
            var top = sys == NoSystem ? TopOther : TopPerSystem;
            sb.AppendLine().AppendLine($"## {sys}: unported by calls ({list.Count} called)").AppendLine()
              .AppendLine("| # | calls | +folded | method |").AppendLine("|---|---|---|---|");
            foreach (var (m, i) in list.Take(top).Select((m, i) => (m, i + 1)))
                sb.AppendLine($"| {i} | {m.Calls:N0} | {m.FoldedCalls:N0} | `{m.Name}` |");
        }
        return sb.ToString();
    }
}
