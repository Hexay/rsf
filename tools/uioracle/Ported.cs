using System.Text.RegularExpressions;
using Mono.Cecil;

namespace UiOracle;

/// <summary>The coverage table of docs/client/UI-PORT.md: per UI DLL, its methods with a body and the `/// port:` tags naming one.</summary>
internal static class Ported
{
    static readonly string[] Dlls = ["Facepunch.Flexbox", "Rust.UI", "UnityEngine.UI", "Unity.TextMeshPro", "Facepunch.UnityEngine", "UnityEngine.CoreModule"];

    static readonly Regex Tag = new(@"^\s*///\s*port:\s*([A-Za-z_][\w.`]*)\.(\w+)(\([^)]*\))?", RegexOptions.Compiled);

    public static int Run(string managed, IReadOnlyList<string> sources, bool listUnresolved)
    {
        var tags = new SortedSet<(string Type, string Method, string Args)>();
        foreach (var file in sources.SelectMany(dir => Directory.EnumerateFiles(dir, "*.rs", SearchOption.AllDirectories)))
        {
            foreach (var line in File.ReadLines(file))
            {
                if (Tag.Match(line) is { Success: true } m) tags.Add((m.Groups[1].Value.Split('.')[^1], m.Groups[2].Value, m.Groups[3].Value));
            }
        }
        Console.WriteLine("| DLL | methods with a body | ported (`/// port:` tags) | share |");
        Console.WriteLine("|---|---|---|---|");
        var left = tags.ToList();
        foreach (var dll in Dlls)
        {
            using var asm = AssemblyDefinition.ReadAssembly(Path.Combine(managed, dll + ".dll"));
            var bodies = Refs.AllTypes(asm.MainModule).SelectMany(t => t.Methods.Where(m => m.HasBody).Select(m => (Type: t.Name, m.Name))).ToList();
            var names = bodies.ToHashSet();
            // A tag may name a property (`T.X` for get_X) or a local function (`Outer.Local` for <Outer>g__Local|n_m).
            foreach (var (type, name) in bodies)
            {
                if (name.StartsWith("get_")) names.Add((type, name[4..]));
                if (Regex.Match(name, @"^<(\w+)>g__(\w+)\|") is { Success: true } local) names.Add((local.Groups[1].Value, local.Groups[2].Value));
            }
            int hit = left.RemoveAll(t => names.Contains((t.Type, t.Method)));
            Console.WriteLine($"| {dll} | {bodies.Count} | {hit} | {100.0 * hit / bodies.Count:F1}% |");
        }
        Console.WriteLine($"\n{tags.Count} tags, {left.Count} name no method of these DLLs (BCL and local helpers)");
        if (listUnresolved)
        {
            foreach (var t in left) Console.WriteLine($"  {t.Type}.{t.Method}{t.Args}");
        }
        return 0;
    }
}
