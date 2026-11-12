using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;

namespace StandinGen;

/// `standingen smoke <out dir> <dir of .cs>`: compiles the files against a generated stand-in, prints errors.
static class Smoke
{
    public static int Run(string outDir, string srcDir)
    {
        var ext = ExternalIndex.Load();
        var refs = ext.ReferencePaths.Append(Path.Combine(outDir, "Assembly-CSharp.dll"))
            .Select(p => (MetadataReference)MetadataReference.CreateFromFile(p));
        var trees = Directory.GetFiles(srcDir, "*.cs").Select(f => CSharpSyntaxTree.ParseText(File.ReadAllText(f), Compiler.ParseOptions, f));
        var comp = CSharpCompilation.Create("StandinSmoke", trees, refs,
            new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, allowUnsafe: true));
        var errors = comp.GetDiagnostics().Where(d => d.Severity == DiagnosticSeverity.Error).ToList();
        foreach (var e in errors) Console.Error.WriteLine(e);
        Console.Error.WriteLine(errors.Count == 0 ? "smoke: clean" : $"smoke: {errors.Count} errors");
        return errors.Count == 0 ? 0 : 1;
    }
}
