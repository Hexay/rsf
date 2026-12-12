using System.Diagnostics;
using System.Text.Json;
using Mono.Cecil;

namespace Rsre;

/// <summary><c>rsre snapshot</c>: method index (Cecil) + full C# source (pinned ilspycmd) for one build.</summary>
internal static class Snapshot
{
    public static int Run(string root, string? buildOverride, string outRoot, bool withSource, string ilspycmd, bool clientOnly = false)
    {
        var managed = BuildInfo.ManagedDir(root);
        var build = buildOverride ?? BuildInfo.ReadBuildId(root)
            ?? throw new InvalidOperationException("no build id found under " + root + "; pass --build");
        var buildDir = Path.Combine(outRoot, build);
        Directory.CreateDirectory(buildDir);

        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(managed);

        var all = new List<string>();
        foreach (var client in clientOnly ? new[] { true } : new[] { false, true })
        {
            var assemblies = AssemblyList(client).Where(a => File.Exists(Path.Combine(managed, a + ".dll"))).ToArray();
            var sw = Stopwatch.StartNew();
            var methods = new List<MethodEntry>();
            foreach (var asm in assemblies)
            {
                var before = methods.Count;
                methods.AddRange(Dedupe(MethodIndexer.Index(Path.Combine(managed, asm + ".dll"), asm, resolver)));
                Console.WriteLine($"  indexed {asm}: {methods.Count - before} methods");
            }
            new BuildIndex(build, managed, DateTime.UtcNow, assemblies, methods).Save(buildDir, client);
            Console.WriteLine($"{(client ? "client index" : "index")}: {methods.Count} methods in {sw.Elapsed.TotalSeconds:0.0}s -> {BuildIndex.PathFor(buildDir, client)}");
            all.AddRange(assemblies);
        }

        if (!withSource) return 0;
        foreach (var asm in all)
        {
            var src = Path.Combine(buildDir, "src", asm);
            if (Directory.Exists(src)) { Console.WriteLine($"  source {asm}: exists, skipped"); continue; }
            var sw = Stopwatch.StartNew();
            var code = Decompile(ilspycmd, Path.Combine(managed, asm + ".dll"), src);
            if (code != 0) { Console.Error.WriteLine($"ilspycmd failed on {asm} (exit {code})"); return code; }
            Console.WriteLine($"  source {asm}: {sw.Elapsed.TotalSeconds:0.0}s");
        }
        return 0;
    }

    /// <summary>Generated members can share a key once ordinals are wildcarded; suffix them in metadata order.</summary>
    private static IEnumerable<MethodEntry> Dedupe(IEnumerable<MethodEntry> entries)
    {
        var seen = new Dictionary<string, int>();
        foreach (var e in entries)
        {
            var n = seen[e.Key] = seen.GetValueOrDefault(e.Key) + 1;
            yield return n == 1 ? e : e with { Key = e.Key + "~" + n };
        }
    }

    private static int Decompile(string ilspycmd, string dll, string outDir)
    {
        Directory.CreateDirectory(outDir);
        var psi = new ProcessStartInfo(ilspycmd) { RedirectStandardOutput = true, RedirectStandardError = true };
        foreach (var arg in new[] { dll, "-p", "-o", outDir }) psi.ArgumentList.Add(arg);
        using var p = Process.Start(psi) ?? throw new InvalidOperationException("could not start " + ilspycmd);
        p.StandardOutput.ReadToEnd();
        var err = p.StandardError.ReadToEnd();
        p.WaitForExit();
        if (p.ExitCode != 0) Console.Error.WriteLine(err);
        return p.ExitCode;
    }

    public static string[] AssemblyList(bool client)
    {
        var path = Path.Combine(AppContext.BaseDirectory, client ? "client-assemblies.json" : "assemblies.json");
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        return doc.RootElement.GetProperty("assemblies").EnumerateArray().Select(e => e.GetString()!).ToArray();
    }
}
