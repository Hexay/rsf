using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using ObjectStream.Data;
using Oxide.Core;
using Oxide.Core.Logging;
using Oxide.Plugins;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;

namespace Oxide.CSharp
{
    /// One Oxide compilation in-process. A plugin whose file has errors gets them as CompilerErrors
    /// and is dropped; the rest recompile (what Oxide.Compiler does), so one broken plugin never
    /// blocks the batch.
    internal static class RoslynCompiler
    {
        private static readonly Lazy<MetadataReference[]> Framework = new Lazy<MetadataReference[]>(LoadFramework);

        // Name prefixes of the extension directory's own libraries plugins may use.
        private static readonly string[] Libraries = { "Newtonsoft.Json", "Assembly-CSharp", "Oxide.", "System.Drawing.Common" };

        internal static byte[] Compile(string name, List<(string path, byte[] data, CompilablePlugin owner)> sources,
            CompilerFile[] references, string[] symbols)
        {
            var parse = new CSharpParseOptions(LanguageVersion.Preview, preprocessorSymbols: symbols);
            var trees = sources.Select(s => (tree: CSharpSyntaxTree.ParseText(
                Encoding.UTF8.GetString(s.data), parse, s.path, Encoding.UTF8), s.owner)).ToList();
            var refs = Framework.Value.Concat(References(references)).ToList();
            var options = new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary,
                optimizationLevel: OptimizationLevel.Release, allowUnsafe: true,
                metadataImportOptions: MetadataImportOptions.Public);
            string assembly = Path.GetFileNameWithoutExtension(name);
            while (trees.Count > 0)
            {
                var comp = CSharpCompilation.Create(assembly, trees.Select(t => t.tree), refs, options);
                using var ms = new MemoryStream();
                var result = comp.Emit(ms);
                if (result.Success) return ms.ToArray();
                var bad = result.Diagnostics.Where(d => d.Severity == DiagnosticSeverity.Error)
                    .GroupBy(d => d.Location.SourceTree).ToList();
                if (bad.Count == 0 || bad.Any(g => g.Key == null || trees.All(t => t.tree != g.Key)))
                    throw new InvalidOperationException(string.Join("\n", bad.SelectMany(g => g).Take(10)));
                foreach (var group in bad)
                {
                    var entry = trees.First(t => t.tree == group.Key);
                    var owners = entry.owner != null ? new[] { entry.owner } : sources.Select(s => s.owner).Where(o => o != null);
                    string errors = string.Join("\n", group.Take(5).Select(Format));
                    foreach (var owner in owners) owner.CompilerErrors = errors;
                    if (entry.owner != null) entry.owner.FailedSourceAt = entry.owner.GetLastModificationTime();
                    trees.RemoveAll(t => t.tree == group.Key || owners.Contains(t.owner));
                }
            }
            return null;
        }

        private static string Format(Diagnostic d)
        {
            var pos = d.Location.GetLineSpan();
            return $"{Path.GetFileName(pos.Path)}({pos.StartLinePosition.Line + 1},{pos.StartLinePosition.Character + 1}): error {d.Id}: {d.GetMessage()}";
        }

        private static IEnumerable<MetadataReference> References(CompilerFile[] files)
        {
            // Framework names (System.Drawing) are already referenced; the host dir's file only satisfies Oxide's check.
            var seen = new HashSet<string>(FrameworkNames.Value, StringComparer.OrdinalIgnoreCase);
            foreach (CompilerFile f in files.Where(f => f?.Data != null))
            {
                if (seen.Add(f.Name)) yield return MetadataReference.CreateFromImage(f.Data, filePath: f.Name);
            }
            string dir = Interface.Oxide.ExtensionDirectory;
            foreach (string path in Directory.GetFiles(dir, "*.dll"))
            {
                string file = Path.GetFileName(path);
                if (Libraries.Any(file.StartsWith) && seen.Add(file))
                    yield return MetadataReference.CreateFromFile(path);
            }
        }

        private static readonly Lazy<string[]> FrameworkNames = new Lazy<string[]>(() => FrameworkPaths().Select(Path.GetFileName).ToArray());

        // The running framework's assemblies (implementation, not reference, assemblies: Roslyn accepts both).
        private static MetadataReference[] LoadFramework() =>
            FrameworkPaths().Select(p => (MetadataReference)MetadataReference.CreateFromFile(p)).ToArray();

        private static IEnumerable<string> FrameworkPaths() =>
            ((string)AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES") ?? "").Split(Path.PathSeparator)
                .Where(p => p.EndsWith(".dll") && !Path.GetFileName(p).StartsWith("Microsoft.CodeAnalysis"));

        internal static void Warmup() => _ = Framework.Value;
    }
}
