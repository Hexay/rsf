using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>A recorded key (node type, member path) ending on a member of a type the old probe tap always wrote as null.</summary>
internal sealed record LostKeyRow(string Node, string Path, string Member, string Type) : IRow
{
    public string Text() => $"key\t{Node}\t{Path}\t{Member}\t{Type}";
}

/// <summary>A method reading such a member, directly or through its getter. <c>From</c>: <c>saved</c>, a Save and a Load use it
/// too; <c>prefab</c>, only constructors assign it; else <c>call</c>, only the record could have told its value.</summary>
internal sealed record LostReadRow(string Key, string Member, string From) : IRow
{
    public string Text() => $"read\t{Key}\t{Member}\t{From}";
}

internal static class LostNulls
{
    /// <summary><c>xref lost-nulls</c>: <paramref name="keys"/> is <c>node type\tmember path</c> lines, the type empty for a static.</summary>
    public static List<IRow> All(LoadedBuild b, IEnumerable<string> keys)
    {
        var byName = b.Types.ToLookup(t => t.Name, StringComparer.Ordinal);
        var rows = new List<IRow>();
        var members = new HashSet<string>(StringComparer.Ordinal);
        var structs = new HashSet<string>(StringComparer.Ordinal);
        foreach (var line in keys)
        {
            var cut = line.IndexOf('\t');
            var (node, path) = (line[..cut], line[(cut + 1)..]);
            var ends = (node.Length == 0 ? Static(b, path) : Classes(byName[node]).Select(t => Follow(t, path.Split('.'))))
                .OfType<(string Member, TypeReference Type)>().ToList();
            if (ends.Count == 0 || !ends.All(e => TapKind.Lost(e.Type))) continue;
            members.UnionWith(ends.Select(e => e.Member));
            structs.UnionWith(ends.Where(e => TapKind.Def(e.Type)?.IsValueType == true).Select(e => e.Member));
            rows.AddRange(ends.Select(e => new LostKeyRow(node, path, e.Member, Short(e.Type))).Distinct());
        }
        rows.AddRange(Readers(b, members, structs));
        return rows;
    }

    /// <summary>A Save using an object says nothing of what else it holds, so only a struct can be <c>saved</c>.</summary>
    private static IEnumerable<IRow> Readers(LoadedBuild b, HashSet<string> members, HashSet<string> structs)
    {
        var bodies = b.Methods.Where(m => m.HasBody).Select(m => (Method: m, Reads: Reads(m, members), Writes: Writes(m, members))).ToList();
        HashSet<string> Used(string name) => bodies.Where(x => x.Method.Name == name).SelectMany(x => x.Reads.Concat(x.Writes)).ToHashSet(StringComparer.Ordinal);
        var saved = Used("Save");
        saved.IntersectWith(Used("Load"));
        saved.IntersectWith(structs);
        var assigned = bodies.Where(x => !x.Method.IsConstructor).SelectMany(x => x.Writes).ToHashSet(StringComparer.Ordinal);
        string From(string m) => saved.Contains(m) ? "saved" : assigned.Contains(m) ? "call" : "prefab";
        return bodies.SelectMany(x => x.Reads.Select(m => new LostReadRow(b.KeyOf(x.Method), m, From(m))))
            .Distinct().OrderBy(r => r.Key, StringComparer.Ordinal).ThenBy(r => r.Member, StringComparer.Ordinal);
    }

    private static SortedSet<string> Reads(MethodDefinition m, HashSet<string> members)
    {
        var into = new SortedSet<string>(StringComparer.Ordinal);
        foreach (var i in m.Body.Instructions)
        {
            if (i.OpCode.Code is Code.Ldfld or Code.Ldflda or Code.Ldsfld or Code.Ldsflda) into.Add(Id((FieldReference)i.Operand));
            else if (i.Operand is MethodReference { HasParameters: false } c && c.Name.StartsWith("get_", StringComparison.Ordinal)
                     && LoadedBuild.TryResolve(c) is { HasBody: true } getter && getter != m)
            {
                into.Add(Id(getter.DeclaringType, c.Name[4..]));
                foreach (var f in getter.Body.Instructions.Select(x => x.Operand).OfType<FieldReference>()) into.Add(Id(f));
            }
        }
        into.IntersectWith(members);
        return into;
    }

    /// <summary>An address taken counts as a write for a struct, which its methods change in place.</summary>
    private static SortedSet<string> Writes(MethodDefinition m, HashSet<string> members)
    {
        var into = new SortedSet<string>(StringComparer.Ordinal);
        foreach (var i in m.Body.Instructions)
            if (i.OpCode.Code is Code.Stfld or Code.Stsfld || (i.OpCode.Code is Code.Ldflda or Code.Ldsflda && ((FieldReference)i.Operand).FieldType.IsValueType))
                into.Add(Id((FieldReference)i.Operand));
            else if (i.Operand is MethodReference { Parameters.Count: 1 } c && c.Name.StartsWith("set_", StringComparison.Ordinal))
                into.Add(Id(LoadedBuild.TryResolve(c)?.DeclaringType ?? c.DeclaringType, c.Name[4..]));
        into.IntersectWith(members);
        return into;
    }

    private static string Id(FieldReference f) => Id(LoadedBuild.TryResolve(f)?.DeclaringType ?? f.DeclaringType, f.Name);

    private static string Id(TypeReference on, string member) => $"{Xref.Name(on)}::{member}";

    private static string Short(TypeReference t) => IlHasher.Normalize(t.FullName);

    /// <summary>A node's class by its short name: a component before a plain class, never a message.</summary>
    private static IEnumerable<TypeDefinition> Classes(IEnumerable<TypeDefinition> named)
    {
        var all = named.Where(t => t.Namespace != "ProtoBuf").ToList();
        var components = all.Where(IsComponent).ToList();
        return components.Count > 0 ? components : all;
    }

    private static bool IsComponent(TypeDefinition t)
    {
        for (TypeDefinition? x = t; x is not null; x = TapKind.Def(x.BaseType))
            if (x.FullName == "UnityEngine.Component" || x.BaseType?.FullName == "UnityEngine.MonoBehaviour") return true;
        return false;
    }

    private static IEnumerable<(string, TypeReference)?> Static(LoadedBuild b, string path)
    {
        var parts = path.Split('.');
        for (var n = parts.Length - 1; n > 0; n--)
        {
            var name = string.Join('.', parts[..n]);
            var types = b.Types.Where(t => t.FullName.Replace('/', '.') == name).ToList();
            if (types.Count > 0) return types.Select(t => Follow(t, parts[n..]));
        }
        return [];
    }

    /// <summary>The member a path ends on and its type; null when a step can't be typed. A <c>*</c> or index steps into a collection.</summary>
    private static (string, TypeReference)? Follow(TypeReference from, string[] path)
    {
        string? member = null;
        TypeReference? t = from;
        foreach (var step in path)
        {
            if (step == "*" || int.TryParse(step, out _))
            {
                t = t is ArrayType a ? a.ElementType : (t as GenericInstanceType)?.GenericArguments[^1];
                if (t is null) return null;
                continue;
            }
            if (t is GenericInstanceType { ElementType.FullName: "System.Nullable`1" } nullable) t = nullable.GenericArguments[0];
            if (Step(t, step) is not { } hit) return null;
            (member, t) = hit;
        }
        return member is null ? null : (member, t);
    }

    /// <summary>What the tap's member lookup finds: a field of any base before a property.</summary>
    private static (string, TypeReference)? Step(TypeReference from, string name)
    {
        foreach (var field in (bool[])[true, false])
            for (TypeReference? t = from; TapKind.Def(t) is { } d; t = d.BaseType is null ? null : Inflate(d.BaseType, t))
            {
                var type = field ? d.Fields.FirstOrDefault(f => f.Name == name)?.FieldType
                    : d.Properties.FirstOrDefault(p => p.Name == name && p.GetMethod is { HasParameters: false })?.PropertyType;
                if (type is not null) return (Id(d, name), Inflate(type, t));
            }
        return null;
    }

    /// <summary><paramref name="t"/> with the type arguments of <paramref name="on"/> put in.</summary>
    private static TypeReference Inflate(TypeReference t, TypeReference? on)
    {
        if (on is not GenericInstanceType g) return t;
        switch (t)
        {
            case GenericParameter { Type: GenericParameterType.Type } p when p.Position < g.GenericArguments.Count:
                return g.GenericArguments[p.Position];
            case ArrayType a:
                return new ArrayType(Inflate(a.ElementType, on), a.Rank);
            case GenericInstanceType i:
                var made = new GenericInstanceType(i.ElementType);
                foreach (var x in i.GenericArguments) made.GenericArguments.Add(Inflate(x, on));
                return made;
            default:
                return t;
        }
    }
}
