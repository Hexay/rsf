using System.Diagnostics;
using StandinGen;

const string Usage = """
    standingen --managed <RustDedicated_Data/Managed> --impl <dir of hand-written partials> --out <dir> [--rounds N] [--ref <dll>]... [--cache <dir>]
    Writes <out>/src/*.cs, Assembly-CSharp.dll, members.tsv and report.txt: a signatures-only stand-in of the
    game's managed API (bodies throw Rsf.Standin.NotImpl) with the impl dir's members compiled in.
    standingen smoke <out dir> <dir of .cs>   compile check against a generated stand-in
    standingen virtuals <stand-in dll> <Managed dir>   methods vanilla lets subclasses override and the stand-in does not
    """;

if (args is ["smoke", var smokeOut, var smokeSrc]) return Smoke.Run(smokeOut, smokeSrc);
if (args is ["virtuals", var vDll, var vManaged])
{
    var lost = Virtuals.Check(vDll, TypeSelection.Load(vManaged, ExternalIndex.Load()));
    foreach (var l in lost) Console.WriteLine(l);
    return lost.Count == 0 ? 0 : 1;
}
var opt = new Dictionary<string, string>();
var extraRefs = new List<string>();
for (int i = 0; i + 1 < args.Length; i += 2)
    if (args[i] == "--ref") extraRefs.Add(args[i + 1]);
    else opt[args[i].TrimStart('-')] = args[i + 1];
if (new[] { "managed", "impl", "out" }.Any(k => !opt.ContainsKey(k))) { Console.Error.WriteLine(Usage); return 2; }
int maxRounds = opt.TryGetValue("rounds", out var r) ? int.Parse(r) : 16;
var outDir = opt["out"];
var srcDir = Path.Combine(outDir, "src");

var sw = Stopwatch.StartNew();
void Step(string what) => Console.Error.WriteLine($"[{sw.Elapsed.TotalSeconds,6:F1}s] {what}");

var ext = ExternalIndex.Load();
var sel = TypeSelection.Load(opt["managed"], ext);
Step($"selected {sel.Emit.Count} types ({sel.Duplicates.Count} duplicate names)");
var impl = ImplIndex.Load(opt["impl"], Compiler.ParseOptions);
var bodyTypes = sel.Order
    .Where(d => d.DeclaringType == null && (TypeSelection.IsIncluded(TypeSelection.Asm(d)) || TypeSelection.IsEngineManaged(d)))
    .GroupBy(TypeSelection.Asm).ToDictionary(g => g.Key, g => g.Select(d => d.FullName).ToList());
int threads = opt.TryGetValue("threads", out var th) ? int.Parse(th) : 4;
var (bodies, cached) = opt.TryGetValue("cache", out var cacheDir)
    ? Bodies.LoadCached(opt["managed"], bodyTypes, threads, cacheDir)
    : (Bodies.Load(opt["managed"], bodyTypes, threads), false);
Step($"{(cached ? "bodies from the cache" : "decompiled bodies")} ({bodies.Failed} types failed)");
var types = new TypeEmit(sel, impl, bodies);
types.Build();
var files = SourceFile.Split(types.Top);
Step($"built {types.All.Count} types, {types.All.Sum(u => u.Members.Count)} members into {files.Count} files");

var virtualized = impl.ApplyVirtual();
Step($"gave {virtualized.Count} impl members vanilla's virtual-ness");
var compiler = new Compiler(ext, extraRefs);
bool ok = compiler.Run(files, impl, maxRounds);
Step(ok ? "compile clean" : $"compile FAILED ({compiler.Unresolved.Count} unresolved errors)");

if (Directory.Exists(srcDir)) foreach (var f in Directory.GetFiles(srcDir, "*.cs")) File.Delete(f);
Directory.CreateDirectory(srcDir);
foreach (var f in files) File.WriteAllText(Path.Combine(srcDir, f.Name), f.Text);
if (ok)
{
    var errs = compiler.Emit(Path.Combine(outDir, "Assembly-CSharp.dll"));
    foreach (var e in errs.Take(20)) Console.Error.WriteLine(e);
    ok = errs.Count == 0;
    File.Copy(ext.NewtonsoftPath, Path.Combine(outDir, "Newtonsoft.Json.dll"), true);
    compiler.EmitFacades(Path.Combine(outDir, "facades"),
        // Game and engine names only: others (websocket-sharp…) are real libraries in the host dir.
        types.All.Select(u => u.Origin).Distinct()
            .Where(a => a != "Assembly-CSharp" && (TypeSelection.IsIncluded(a) || a.StartsWith("UnityEngine")))
            .Append("System.Drawing")); // only for Oxide's file check: the plugin compiler references the framework's
    // Mono's BCL, for the plugin compiler's surface (dotnet/oxide/Oxide.CSharp/MonoSurface.cs).
    var bcl = Directory.CreateDirectory(Path.Combine(outDir, "monobcl")).FullName;
    foreach (var p in Directory.GetFiles(opt["managed"], "*.dll").Where(p => Path.GetFileName(p) is "mscorlib.dll" or "netstandard.dll" or "System.dll" || Path.GetFileName(p).StartsWith("System.")))
        File.Copy(p, Path.Combine(bcl, Path.GetFileName(p)), true);
    Step(ok ? "emitted Assembly-CSharp.dll" : "emit FAILED");
}
var notVirtual = ok ? Virtuals.Check(Path.Combine(outDir, "Assembly-CSharp.dll"), sel) : [];
Step($"{notVirtual.Count} vanilla-overridable methods are not overridable in the stand-in");

Report.WriteMembers(Path.Combine(outDir, "members.tsv"), types.All);
var peakMb = File.ReadLines("/proc/self/status").FirstOrDefault(l => l.StartsWith("VmHWM:"))?.Split(' ', StringSplitOptions.RemoveEmptyEntries)[1] is { } kb
    ? long.Parse(kb) / 1024 : -1;
var srcMb = files.Sum(f => (long)f.Text.Length) / 1_000_000.0;
Report.Write(Path.Combine(outDir, "report.txt"),
[
    $"stand-in of {opt["managed"]} (impl {opt["impl"]})",
    $"result: {(ok ? "clean compile" : "FAILED")}; wall {sw.Elapsed.TotalSeconds:F0}s; peak RSS {peakMb} MB; {files.Count} files, {srcMb:F1} MB source",
    $"impl members given vanilla's virtual-ness ({virtualized.Count}): {string.Join("; ", virtualized)}",
    $"vanilla-overridable, not overridable here ({notVirtual.Count}): {string.Join("; ", notVirtual)}",
], sel, types.All, compiler);
Step($"wrote {outDir}/report.txt (peak RSS {peakMb} MB)");
foreach (var e in compiler.Unresolved.Take(20)) Console.Error.WriteLine(e);
return ok ? 0 : 1;
