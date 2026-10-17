using System.Text.Json;
using Mono.Cecil;

namespace Rsre;

/// <summary>One method in a build. <see cref="Key"/> is stable across builds; <see cref="Token"/> is not.</summary>
internal sealed record MethodEntry(string Key, string Assembly, string Type, string Hash, int IlSize, bool Generated, int Token);

internal sealed record BuildIndex(string Build, string ManagedDir, DateTime CreatedUtc, string[] Assemblies, List<MethodEntry> Methods)
{
    private static readonly JsonSerializerOptions Json = new() { WriteIndented = false };

    public static string PathFor(string buildDir) => Path.Combine(buildDir, "index.json");

    public void Save(string buildDir) => File.WriteAllText(PathFor(buildDir), JsonSerializer.Serialize(this, Json));

    public static BuildIndex Load(string buildDir) =>
        JsonSerializer.Deserialize<BuildIndex>(File.ReadAllText(PathFor(buildDir)))
        ?? throw new InvalidDataException("empty index in " + buildDir);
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
