using System.Globalization;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

internal sealed record ConvarRow(
    string Name, string Kind, string[] Attributes, string[] Flags, string ValueType, string Member,
    string? Help, string? Default, bool InConsoleGen) : IRow
{
    public string Text() =>
        $"{Name,-48} {Kind,-7} {ValueType,-10} = {Default ?? "?"}  [{string.Join(",", Attributes.Concat(Flags))}]{(InConsoleGen ? "" : " !gen")}\n"
        + $"    {Member}{(Help is null ? "" : "\n    " + Help)}";
}

/// <summary>
/// Every member carrying a <c>ConsoleVar</c>-derived attribute (ServerVar, ClientVar, ServerUserVar, …),
/// named <c>factory.member</c> lowercased, as ConsoleGen registers them.
/// </summary>
internal static class Convars
{
    private const string Root = "ConsoleVar";

    public static List<IRow> All(LoadedBuild b)
    {
        var attrTypes = Xref.Subclasses(b, Root).Cast<TypeRow>().Select(r => r.Type).Append(Root).ToHashSet();
        var registered = ConsoleGenStrings(b);
        var rows = new List<IRow>();
        foreach (var t in b.Types)
        {
            var factory = Factory(t);
            foreach (var member in Members(t))
            {
                var attrs = member.CustomAttributes.Where(a => attrTypes.Contains(Xref.Name(a.AttributeType))).ToList();
                if (attrs.Count == 0) continue;
                var name = (Named(attrs, "Name") ?? member.Name).ToLowerInvariant();
                var full = factory is null ? name : factory + "." + name;
                var flags = attrs.SelectMany(a => a.Fields.Concat(a.Properties))
                    .Where(n => n.Argument.Value is true).Select(n => n.Name).Distinct().Order(StringComparer.Ordinal).ToArray();
                rows.Add(new ConvarRow(
                    full, member is MethodDefinition ? "command" : "var",
                    attrs.Select(a => a.AttributeType.Name).Distinct().ToArray(), flags, ValueType(member), MemberKey(b, member),
                    Named(attrs, "Help"), Named(attrs, "Default") ?? StaticDefault(member), registered.Contains(full)));
            }
        }
        return rows.OrderBy(r => ((ConvarRow)r).Name, StringComparer.Ordinal).ToList();
    }

    private static IEnumerable<IMemberDefinition> Members(TypeDefinition t) =>
        t.Fields.Cast<IMemberDefinition>().Concat(t.Properties).Concat(t.Methods);

    private static string? Factory(TypeDefinition t)
    {
        for (var cur = t; cur != null; cur = cur.DeclaringType)
        {
            var f = cur.CustomAttributes.FirstOrDefault(a => a.AttributeType.Name == "Factory" && a.ConstructorArguments.Count == 1);
            if (f?.ConstructorArguments[0].Value is string s) return s;
        }
        return null;
    }

    private static string? Named(IEnumerable<CustomAttribute> attrs, string name) =>
        attrs.SelectMany(a => a.Fields.Concat(a.Properties)).Where(n => n.Name == name).Select(n => n.Argument.Value as string).FirstOrDefault(v => v != null);

    private static string ValueType(IMemberDefinition m) => m switch
    {
        FieldDefinition f => f.FieldType.Name,
        PropertyDefinition p => p.PropertyType.Name,
        _ => "-",
    };

    private static string MemberKey(LoadedBuild b, IMemberDefinition m) =>
        m is MethodDefinition md ? b.KeyOf(md) : IlHasher.Normalize(m.DeclaringType.FullName) + "::" + m.Name;

    /// <summary>All ldstr in ConsoleGen — the generated registry; a convar missing from it is never registered.</summary>
    private static HashSet<string> ConsoleGenStrings(LoadedBuild b) =>
        b.Types.Where(t => t.FullName == "ConsoleGen").SelectMany(t => t.Methods).Where(m => m.HasBody)
            .SelectMany(m => m.Body.Instructions).Where(i => i.OpCode.Code == Code.Ldstr).Select(i => (string)i.Operand).ToHashSet();

    /// <summary>The constant a static .cctor stores into the field (or the field a trivial static getter returns).</summary>
    private static string? StaticDefault(IMemberDefinition member)
    {
        var field = member switch
        {
            FieldDefinition { IsStatic: true } f => f,
            PropertyDefinition { GetMethod: { IsStatic: true, HasBody: true } g } when g.Body.Instructions.Count <= 3 => g.Body.Instructions
                .Where(i => i.OpCode.Code == Code.Ldsfld).Select(i => i.Operand).OfType<FieldReference>().FirstOrDefault() is { } r ? LoadedBuild.TryResolve(r) : null,
            _ => null,
        };
        if (field?.DeclaringType.Methods.FirstOrDefault(m => m.Name == ".cctor") is not { HasBody: true } cctor) return null;
        string? value = null;
        foreach (var ins in cctor.Body.Instructions)
            if (ins.OpCode.Code == Code.Stsfld && ins.Operand is FieldReference fr && fr.Name == field.Name)
                value = Constant(ins.Previous, field.FieldType);
        return value;
    }

    private static string? Constant(Instruction? ins, TypeReference type)
    {
        while (ins is not null && ins.OpCode.Name.StartsWith("conv.", StringComparison.Ordinal)) ins = ins.Previous;
        if (ins is null) return null;
        var c = ins.OpCode.Code;
        object? v = c switch
        {
            Code.Ldstr => "\"" + ins.Operand + "\"",
            Code.Ldnull => "null",
            Code.Ldc_I4_M1 => -1,
            >= Code.Ldc_I4_0 and <= Code.Ldc_I4_8 => c - Code.Ldc_I4_0,
            Code.Ldc_I4_S => (int)(sbyte)ins.Operand,
            Code.Ldc_I4 or Code.Ldc_I8 or Code.Ldc_R4 or Code.Ldc_R8 => ins.Operand,
            _ => null,
        };
        if (v is int i && type.FullName == "System.Boolean") return i != 0 ? "true" : "false";
        return v is null ? null : Convert.ToString(v, CultureInfo.InvariantCulture);
    }
}
