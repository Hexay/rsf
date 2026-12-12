using System.Text.Json;
using Mono.Cecil;

namespace Rsre;

/// <summary>One method in a build. <see cref="Key"/> is stable across builds; <see cref="Token"/> is not.</summary>
internal sealed record MethodEntry(string Key, string Assembly, string Type, string Hash, int IlSize, bool Generated, int Token);

internal sealed record BuildIndex(string Build, string ManagedDir, DateTime CreatedUtc, string[] Assemblies, List<MethodEntry> Methods)
{
    private static readonly JsonSerializerOptions Json = new() { WriteIndented = false };

    /// <summary><c>index.json</c> (assemblies.json), or <c>client-index.json</c> (client-assemblies.json): README.md § Client assemblies.</summary>
    public static string PathFor(string buildDir, bool client = false) => Path.Combine(buildDir, client ? "client-index.json" : "index.json");

    public void Save(string buildDir, bool client = false) => File.WriteAllText(PathFor(buildDir, client), JsonSerializer.Serialize(this, Json));

    public static BuildIndex Load(string buildDir, bool client = false) =>
        JsonSerializer.Deserialize<BuildIndex>(File.ReadAllText(PathFor(buildDir, client)))
        ?? throw new InvalidDataException("empty index in " + buildDir);

    public static BuildIndex? LoadClient(string buildDir) => File.Exists(PathFor(buildDir, client: true)) ? Load(buildDir, client: true) : null;

    /// <summary>This index plus the client one, for xref/show. Both must come from one Managed dir: LoadedBuild opens every assembly there.</summary>
    public BuildIndex WithClient(BuildIndex client)
    {
        if (!SameDir(ManagedDir, client.ManagedDir))
            throw new InvalidOperationException($"index.json is from {ManagedDir}, client-index.json from {client.ManagedDir}; re-snapshot both from one install");
        var extra = client.Assemblies.Except(Assemblies).ToHashSet();
        return this with
        {
            Assemblies = Assemblies.Concat(client.Assemblies.Where(extra.Contains)).ToArray(),
            Methods = Methods.Concat(client.Methods.Where(m => extra.Contains(m.Assembly))).ToList(),
        };
    }

    private static bool SameDir(string a, string b) =>
        string.Equals(Path.GetFullPath(a).TrimEnd('/', '\\'), Path.GetFullPath(b).TrimEnd('/', '\\'), StringComparison.OrdinalIgnoreCase);
}

internal static class MethodIndexer
{
    public static IEnumerable<MethodEntry> Index(string dllPath, string assembly, IAssemblyResolver resolver)
    {
        using var module = ModuleDefinition.ReadModule(dllPath, new ReaderParameters { AssemblyResolver = resolver, ReadSymbols = false });
        foreach (var type in module.GetTypes())
        foreach (var method in type.Methods)
        {
            yield return new MethodEntry(
                Key(method), assembly, IlHasher.Normalize(type.FullName), IlHasher.Hash(method),
                method.HasBody ? method.Body.CodeSize : 0, IlHasher.IsGenerated(method), method.MetadataToken.ToInt32());
        }
    }

    /// <summary><c>Namespace.Type/Nested::Name`arity(ParamType,…)</c>, generated ordinals wildcarded.</summary>
    public static string Key(MethodDefinition m)
    {
        var arity = m.HasGenericParameters ? "`" + m.GenericParameters.Count : "";
        var ps = string.Join(",", m.Parameters.Select(p => p.ParameterType.FullName));
        return IlHasher.Normalize($"{m.DeclaringType.FullName}::{m.Name}{arity}({ps})");
    }
}
