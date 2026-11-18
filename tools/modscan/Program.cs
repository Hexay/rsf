using System.Text.Json;
using System.Text.Json.Serialization;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Modscan;

const string Usage = """
    modscan --managed <RustDedicated_Data/Managed> --oxide <dir with Oxide.*.dll> --opj <Rust.opj>
            --plugins <dir of *.cs> --harmony <dir of mod dirs> --out <usage.json> --tables <tables.md>
    Each plugin file and each Harmony mod directory is compiled on its own against the server's assemblies.
    """;

var opt = new Dictionary<string, string>();
for (int i = 0; i + 1 < args.Length; i += 2) opt[args[i].TrimStart('-')] = args[i + 1];
string[] required = ["managed", "oxide", "opj", "plugins", "harmony", "out", "tables"];
if (required.Any(k => !opt.ContainsKey(k))) { Console.Error.WriteLine(Usage); return 2; }

var refs = Layers.LoadReferences(opt["managed"], opt["oxide"]);
var hooks = HookCatalog.Load(opt["opj"], opt["oxide"]);
var parse = new CSharpParseOptions(LanguageVersion.Latest, preprocessorSymbols: ["RUST", "OXIDE"]);
var compileOpts = new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, allowUnsafe: true,
    metadataImportOptions: MetadataImportOptions.All, nullableContextOptions: NullableContextOptions.Enable);

ModRecord Analyze(string name, string group, string[] files)
{
    var trees = files.Select(f => CSharpSyntaxTree.ParseText(File.ReadAllText(f), parse, f)).ToList();
    var comp = CSharpCompilation.Create(name, trees, refs, compileOpts);
    var errors = comp.GetDiagnostics().Where(d => d.Severity == DiagnosticSeverity.Error).ToList();
    var rec = new ModRecord
    {
        Name = name, Group = group, Files = files.Length,
        Loc = files.Sum(f => File.ReadLines(f).Count(l => l.Trim().Length > 0)),
        Errors = errors.Count,
        ErrorCodes = errors.GroupBy(d => d.Id).ToDictionary(g => g.Key, g => g.Count()),
    };
    if (Environment.GetEnvironmentVariable("MODSCAN_DIAG") == "1")
        foreach (var g in errors.GroupBy(e => $"{e.Id}: {e.GetMessage()}").OrderByDescending(g => g.Count()))
            Console.Error.WriteLine($"  {g.Count(),4}× {g.Key}");
    new UsageWalker(comp, rec, hooks).Walk();
    new HarmonyScan(comp, rec).Scan();
    Console.Error.WriteLine($"{group,-12} {name,-36} uses={rec.Uses.Count,4} hooks={rec.Hooks.Count,3} patches={rec.Patches.Count,3} errors={rec.Errors}");
    return rec;
}

var mods = new List<ModRecord>();
foreach (var f in Directory.GetFiles(opt["plugins"], "*.cs").Order())
    mods.Add(Analyze(Path.GetFileNameWithoutExtension(f), "oxide", [f]));
foreach (var d in Directory.GetDirectories(opt["harmony"]).Order())
{
    var parts = Path.GetFileName(d).Split("__", 2);
    mods.Add(Analyze(parts[1], parts[0], Directory.GetFiles(d, "*.cs", SearchOption.AllDirectories)));
}

var json = new JsonSerializerOptions { WriteIndented = true, Converters = { new JsonStringEnumConverter() },
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull };
var summary = Report.Summarize(mods, hooks);
File.WriteAllText(opt["out"], JsonSerializer.Serialize(new { build = BuildOf(opt["managed"]), summary, mods }, json));
File.WriteAllText(opt["tables"], Report.Markdown(mods, hooks, summary));
Console.Error.WriteLine($"wrote {opt["out"]} and {opt["tables"]}");
return 0;

static string BuildOf(string managed) =>
    Path.GetFileName(Path.GetDirectoryName(Path.GetDirectoryName(Path.GetFullPath(managed).TrimEnd('/')))) ?? "?";
