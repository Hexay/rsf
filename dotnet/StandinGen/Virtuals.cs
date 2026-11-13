using Mono.Cecil;

namespace StandinGen;

/// Methods vanilla lets a subclass override but the emitted stand-in does not (a plugin's `override` of one
/// fails to compile). Compared on the emitted assembly, so impls and compile fix-ups are covered too.
static class Virtuals
{
    static bool Overridable(MethodDefinition m) => m.IsVirtual && !m.IsFinal && !m.IsStatic && !m.DeclaringType.IsSealed;

    static string Key(MethodDefinition m) => m.Name + "(" + string.Join(",", m.Parameters.Select(p => p.ParameterType.Name)) + ")";

    static IEnumerable<TypeDefinition> All(IEnumerable<TypeDefinition> types) =>
        types.SelectMany(t => All(t.NestedTypes).Prepend(t));

    public static List<string> Check(string dll, TypeSelection sel)
    {
        var lost = new List<string>();
        using var mod = ModuleDefinition.ReadModule(dll, new ReaderParameters { ReadingMode = ReadingMode.Deferred });
        foreach (var t in All(mod.Types))
        {
            if (!sel.Emit.Contains(t.FullName) || !sel.Defs.TryGetValue(t.FullName, out var v) || v.IsSealed) continue;
            var ours = t.Methods.Where(m => !m.IsConstructor).ToLookup(Key);
            foreach (var m in v.Methods.Where(Overridable))
                if (ours[Key(m)].FirstOrDefault() is { } s && !Overridable(s))
                    lost.Add($"{t.FullName}.{Key(m)}");
        }
        lost.Sort(StringComparer.Ordinal);
        return lost;
    }
}
