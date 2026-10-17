using System.Reflection.Metadata.Ecma335;
using ICSharpCode.Decompiler;
using ICSharpCode.Decompiler.CSharp;
using Mono.Cecil;

namespace Rsre;

/// <summary><c>rsre show</c>: decompile the methods whose key contains a substring, from the build's own DLLs.</summary>
internal static class Show
{
    private const int MaxMatches = 20;

    public static int Run(BuildIndex index, string query, bool canonicalIl)
    {
        var matches = index.Methods.Where(m => !m.Generated && m.Key.Contains(query, StringComparison.Ordinal)).Take(MaxMatches + 1).ToList();
        if (matches.Count == 0) { Console.Error.WriteLine("no method key contains " + query); return 1; }
        if (matches.Count > MaxMatches)
        {
            Console.Error.WriteLine($"more than {MaxMatches} matches; narrow the query. First few:");
            foreach (var m in matches.Take(5)) Console.Error.WriteLine("  " + m.Key);
            return 1;
        }

        if (canonicalIl) return PrintCanonical(index, matches);

        var settings = new DecompilerSettings { ThrowOnAssemblyResolveErrors = false };
        foreach (var group in matches.GroupBy(m => m.Assembly))
        {
            var decompiler = new CSharpDecompiler(Path.Combine(index.ManagedDir, group.Key + ".dll"), settings);
            foreach (var m in group)
            {
                Console.WriteLine($"// {m.Key}   [{m.Assembly}, hash {m.Hash}]");
                Console.WriteLine(decompiler.DecompileAsString(MetadataTokens.EntityHandle(m.Token)));
            }
        }
        return 0;
    }

    /// <summary>The exact text each hash is taken over — diff two builds' output to see why a hash moved.</summary>
    private static int PrintCanonical(BuildIndex index, List<MethodEntry> matches)
    {
        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(index.ManagedDir);
        foreach (var group in matches.GroupBy(m => m.Assembly))
        {
            using var module = ModuleDefinition.ReadModule(Path.Combine(index.ManagedDir, group.Key + ".dll"), new ReaderParameters { AssemblyResolver = resolver });
            foreach (var m in group)
            {
                Console.WriteLine($"// {m.Key}   [{m.Assembly}, hash {m.Hash}]");
                Console.Write(IlHasher.Canonical((MethodDefinition)module.LookupToken(m.Token)));
            }
        }
        return 0;
    }
}
