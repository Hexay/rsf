using System.Globalization;
using Mono.Cecil;

namespace Rsre;

/// <summary>A recorded path holding an enum: <c>flags</c> with the mask of its defined bits, or <c>values</c> with each one.</summary>
internal sealed record EnumPathRow(string Path, string Kind, string Of) : IRow
{
    public string Text() => $"{Path}\t{Kind}\t{Of}";
}

/// <summary><c>xref enum-paths &lt;file&gt;</c>: the enums among its lines <c>Type TAB a.b.c</c> (node fields) and
/// <c>arg:Type.Method TAB name</c>.</summary>
internal static class EnumPaths
{
    public static List<IRow> All(LoadedBuild b, string file)
    {
        var types = b.Types.GroupBy(t => t.Name).ToDictionary(g => g.Key, g => g.ToList());
        var args = b.Methods.Where(m => m.HasParameters)
            .SelectMany(m => Names(m.DeclaringType).Select(t => ($"arg:{t}.{m.Name}", m)))
            .ToLookup(x => x.Item1, x => x.m);
        var rows = new List<IRow>();
        foreach (var line in File.ReadLines(file))
        {
            var (owner, path) = (line.Split('\t')[0], line.Split('\t')[1]);
            var found = owner.StartsWith("arg:", StringComparison.Ordinal)
                ? args[owner].SelectMany(m => m.Parameters).Where(p => p.Name == path).Select(p => p.ParameterType)
                : types.GetValueOrDefault(owner, []).Select(t => Walk(t, path.Split('.')));
            // same-named types (or overloads) that disagree name no type
            if (found.DistinctBy(t => t?.FullName).ToList() is [{ } t] && ReadSets.Resolve(t) is { IsEnum: true } e) rows.Add(Row(line, e));
        }
        return rows;
    }

    private static IEnumerable<string> Names(TypeDefinition t)
    {
        var nested = t.Name;
        for (var d = t.DeclaringType; d is not null; t = d, d = d.DeclaringType) nested = $"{d.Name}.{nested}";
        yield return nested;
        if (t.Namespace.Length > 0) yield return $"{t.Namespace}.{nested}";
    }

    private static TypeReference? Walk(TypeReference? at, string[] path)
    {
        foreach (var seg in path)
        {
            at = at is null ? null : seg == "*" ? Element(at) : Member(at, seg.Split('@')[0]);
            if (at is null) return null;
        }
        return at;
    }

    private static TypeReference? Element(TypeReference t) =>
        t is ArrayType a ? a.ElementType : t is GenericInstanceType { GenericArguments.Count: 1 } g ? g.GenericArguments[0] : null;

    private static TypeReference? Member(TypeReference t, string name)
    {
        for (var d = ReadSets.Resolve(t); d is not null; d = d.BaseType is null ? null : ReadSets.Resolve(d.BaseType))
        {
            if (d.Fields.FirstOrDefault(f => f.Name == name) is { } f) return f.FieldType;
            if (d.Properties.FirstOrDefault(p => p.Name == name) is { } p) return p.PropertyType;
        }
        return null;
    }

    private static EnumPathRow Row(string path, TypeDefinition e)
    {
        var values = e.Fields.Where(f => f.HasConstant).Select(f => Convert.ToDecimal(f.Constant, CultureInfo.InvariantCulture)).Distinct().Order().ToList();
        if (!e.CustomAttributes.Any(a => a.AttributeType.Name == "FlagsAttribute")) return new(path, "values", string.Join(',', values));
        var mask = values.Aggregate(0UL, (m, v) => m | (v < 0 ? (uint)(long)v : (ulong)v));
        return new(path, "flags", mask.ToString(CultureInfo.InvariantCulture));
    }
}
