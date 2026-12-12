using System.Text.Json;
using System.Text.Json.Serialization;
using Mono.Cecil;

namespace Rsre.Layouts;

internal sealed record ScriptLayout(string Assembly, string Kind, List<string> Bases, List<LayoutField> Fields);

internal sealed record LayoutFile(
    string Build, string ManagedDir,
    SortedDictionary<string, ScriptLayout> Scripts,
    SortedDictionary<string, List<LayoutField>> Types,
    SortedDictionary<string, EnumLayout> Enums);

/// <summary><c>rsre layouts</c>: Unity-serialized field layouts of every script type in an install's Managed dir.</summary>
internal static class LayoutCommand
{
    private static readonly JsonSerializerOptions Json = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    public static int Run(string root, string? buildOverride, string outRoot)
    {
        var managed = BuildInfo.ManagedDir(root);
        var build = buildOverride ?? BuildInfo.ReadBuildId(root)
            ?? throw new InvalidOperationException("no build id found under " + root + "; pass --build");
        var resolver = new DefaultAssemblyResolver();
        resolver.AddSearchDirectory(managed);

        var modules = new List<ModuleDefinition>();
        foreach (var dll in Directory.EnumerateFiles(managed, "*.dll").Order(StringComparer.Ordinal))
        {
            try { modules.Add(ModuleDefinition.ReadModule(dll, new ReaderParameters { AssemblyResolver = resolver })); }
            catch (BadImageFormatException) { Console.WriteLine($"  skipped {Path.GetFileName(dll)}: not a managed assembly"); }
        }

        var file = Build(build, managed, modules);
        foreach (var m in modules) m.Dispose();

        var path = Path.Combine(outRoot, build, "layouts.json");
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, JsonSerializer.Serialize(file, Json));
        Console.WriteLine($"layouts: {file.Scripts.Count} scripts ({file.Scripts.Values.Sum(s => s.Fields.Count)} fields), " +
                          $"{file.Types.Count} nested types, {file.Enums.Count} enums from {modules.Count} assemblies -> {path}");
        return 0;
    }

    public static LayoutFile Build(string build, string managedDir, IEnumerable<ModuleDefinition> modules)
    {
        var rules = new LayoutRules();
        var scripts = new SortedDictionary<string, ScriptLayout>(StringComparer.Ordinal);
        foreach (var module in modules)
        foreach (var type in module.GetTypes())
        {
            // a MonoScript names a top-level, closed class; nested and open generic ones can't be one
            if (type.IsNested || type.HasGenericParameters || !LayoutRules.IsScript(type)) continue;
            var asm = module.Assembly.Name.Name;
            var kind = LayoutRules.Derives(type, "UnityEngine.MonoBehaviour") ? "MonoBehaviour" : "ScriptableObject";
            var layout = new ScriptLayout(asm, kind, LayoutRules.Bases(type), rules.FieldsOf(type));
            if (!scripts.TryAdd(type.FullName, layout)) scripts[type.FullName + "@" + asm] = layout;
        }
        return new LayoutFile(build, managedDir, scripts, rules.Types, rules.Enums);
    }
}
