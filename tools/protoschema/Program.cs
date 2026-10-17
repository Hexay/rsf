using Rsre;

namespace ProtoSchema;

/// <summary>CLI entry. Usage: README.md.</summary>
internal static class Program
{
    private const string Usage = """
        protoschema extract <server-or-archive-dir> [--build <id>] [--out <schema.json>]
        protoschema diff <old schema.json> <new schema.json>
        """;

    public static int Main(string[] args)
    {
        try
        {
            return args switch
            {
                ["extract", var root, .. var rest] => Extract(root, Opt(rest, "--build"), Opt(rest, "--out")),
                ["diff", var a, var b] => Diff(a, b),
                _ => Fail(Usage),
            };
        }
        catch (Exception ex) when (ex is ShapeException or IOException or InvalidOperationException or ArgumentException)
        {
            return Fail(ex.Message);
        }
    }

    private static int Extract(string root, string? build, string? outPath)
    {
        var managed = BuildInfo.ManagedDir(root);
        build ??= BuildInfo.ReadBuildId(root) ?? throw new ArgumentException("no build id under " + root + "; pass --build");
        var schema = Extractor.Run(Path.Combine(managed, "Rust.Data.dll"), build);
        outPath ??= Path.Combine(RepoRoot(), "data", "schema", build, "schema.json");
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(outPath))!);
        File.WriteAllText(outPath, schema.ToJson());
        var byKind = schema.Messages.GroupBy(m => m.Kind).OrderBy(g => g.Key).Select(g => $"{g.Count()} {g.Key}");
        Console.WriteLine($"build {build}: {schema.Messages.Count} messages ({string.Join(", ", byKind)}), "
            + $"{schema.Messages.Sum(m => m.Fields.Count)} fields, {schema.Enums.Count} enums, {schema.Wrappers.Count} wrappers -> {outPath}");
        return 0;
    }

    private static int Diff(string a, string b)
    {
        var (old, now) = (SchemaDoc.Load(a), SchemaDoc.Load(b));
        var lines = SchemaDiff.Compute(old, now);
        Console.WriteLine($"# schema {old.Build} -> {now.Build}: {lines.Count} changes");
        foreach (var l in lines) Console.WriteLine(l);
        return 0;
    }

    private static string? Opt(string[] rest, string name)
    {
        var i = Array.IndexOf(rest, name);
        return i >= 0 && i + 1 < rest.Length ? rest[i + 1] : null;
    }

    /// <summary>The repo root, found by walking up from the binary.</summary>
    private static string RepoRoot()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir != null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && Directory.Exists(Path.Combine(dir.FullName, "tools", "protoschema")))
                return dir.FullName;
        return Directory.GetCurrentDirectory();
    }

    private static int Fail(string message)
    {
        Console.Error.WriteLine(message);
        return 1;
    }
}
