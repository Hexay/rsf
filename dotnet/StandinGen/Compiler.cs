using System.Diagnostics;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

namespace StandinGen;

/// In-process Roslyn compile with a fix-up loop: every error is mapped back to the item whose span holds it,
/// that item is dropped (or its class made abstract, for CS0534), and the touched files are recompiled.
/// Declaration diagnostics are cleared first (cheap), then full diagnostics.
/// extraRefs (--ref) are compile references for the Impl files only; generated code never names their types.
sealed class Compiler(ExternalIndex ext, IReadOnlyList<string> extraRefs)
{
    public static readonly CSharpParseOptions ParseOptions = new(LanguageVersion.Latest);
    const string Usings = "global using __rsf = global::Rsf.Standin.NotImpl;\n";

    static readonly CSharpCompilationOptions Options = new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary)
        .WithAllowUnsafe(true).WithOptimizationLevel(OptimizationLevel.Release)
        .WithNullableContextOptions(NullableContextOptions.Disable).WithWarningLevel(0)
        .WithGeneralDiagnosticOption(ReportDiagnostic.Suppress).WithConcurrentBuild(true).WithDeterministic(true);

    public CSharpCompilation? Compilation { get; private set; }
    public readonly List<string> Unresolved = [];
    public readonly List<string> RoundLog = [];

    public bool Run(List<SourceFile> files, ImplIndex impl, int maxRounds)
    {
        var owner = new Dictionary<SyntaxTree, SourceFile>();
        foreach (var f in files)
        {
            f.Render();
            f.Tree = CSharpSyntaxTree.ParseText(f.Text, ParseOptions, f.Name);
            owner[f.Tree] = f;
        }
        var usings = CSharpSyntaxTree.ParseText(Usings, ParseOptions, "_usings.cs");
        var refs = ext.ReferencePaths.Concat(extraRefs).Select(p => (MetadataReference)MetadataReference.CreateFromFile(p));
        Compilation = CSharpCompilation.Create("Assembly-CSharp", files.Select(f => f.Tree!).Append(usings).Concat(impl.Trees), refs, Options);

        bool declOnly = true;
        for (int round = 1; round <= maxRounds; round++)
        {
            var sw = Stopwatch.StartNew();
            var diags = declOnly ? Compilation.GetDeclarationDiagnostics() : Compilation.GetDiagnostics();
            var errors = diags.Where(d => d.Severity == DiagnosticSeverity.Error).ToList();
            Log($"round {round} ({(declOnly ? "declarations" : "full")}): {errors.Count} errors, {sw.Elapsed.TotalSeconds:F1}s");
            if (errors.Count == 0)
            {
                if (!declOnly) return true;
                declOnly = false;
                continue;
            }
            Unresolved.Clear();
            var dirty = new HashSet<SourceFile>();
            var touched = new HashSet<Item>();
            foreach (var e in errors)
            {
                var tree = e.Location.SourceTree;
                var item = tree != null && owner.TryGetValue(tree, out var f) ? f.Find(e.Location.SourceSpan.Start) : null;
                if (item == null) { Unresolved.Add(e.ToString()); continue; }
                if (!touched.Add(item)) continue;
                if (Fix(item, e)) dirty.Add(owner[tree!]);
            }
            if (dirty.Count == 0) return false;
            foreach (var f in dirty)
            {
                var old = f.Tree!;
                f.Render();
                f.Tree = CSharpSyntaxTree.ParseText(f.Text, ParseOptions, f.Name);
                owner.Remove(old);
                owner[f.Tree] = f;
                Compilation = Compilation.ReplaceSyntaxTree(old, f.Tree);
            }
        }
        return false;
    }

    void Log(string line)
    {
        RoundLog.Add(line);
        Console.Error.WriteLine(line);
    }

    static bool Fix(Item item, Diagnostic e)
    {
        var msg = e.GetMessage();
        var reason = $"compile {e.Id}: {(msg.Length > 200 ? msg[..200] + "…" : msg)}";
        var u = item.Unit;
        if (item.Kind == ItemKind.Type && e.Id == "CS0534" && u.Kind == "class" && !u.Mods.Contains("static"))
        {
            if (u.ForceAbstract) return false;
            u.ForceAbstract = true;
            u.Notes.Add("made abstract: " + reason);
            return true;
        }
        if (item.Dropped != null) return false;
        if (item.Fallback != null)
        {
            item.Text = item.Fallback;
            item.Fallback = null;
            item.Status = item.Status == "body" ? "throw" : item.Status;
            item.BodyError = reason;
            return true;
        }
        item.Dropped = reason;
        return true;
    }

    public IReadOnlyList<Diagnostic> Emit(string path)
    {
        var r = Compilation!.Emit(path);
        return r.Diagnostics.Where(d => d.Severity == DiagnosticSeverity.Error).ToList();
    }

    /// Empty assemblies named after each mirrored game/engine assembly: Oxide fails a plugin's
    /// `// Reference: X` unless X.dll exists, while the types themselves are all in the stand-in.
    public void EmitFacades(string dir, IEnumerable<string> names)
    {
        Directory.CreateDirectory(dir);
        var corlib = Compilation!.References.First(r => r.Display?.EndsWith("System.Runtime.dll") == true);
        foreach (var n in names)
            CSharpCompilation.Create(n, [], [corlib], new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary).WithDeterministic(true))
                .Emit(Path.Combine(dir, n + ".dll"));
    }
}
