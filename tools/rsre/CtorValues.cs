using System.Globalization;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>A literal an instance ctor of <see cref="Type"/> stores in its own or a base's field (<c>this.f = 2f</c>):
/// <see cref="Value"/> is a JSON scalar (a float as its bits, <c>0x…</c>, as vectors record it). A field the type's
/// ctors give different literals, or a non-literal, is left out.</summary>
internal sealed record CtorValueRow(string Type, string Field, string Value) : IRow
{
    public string Text() => $"{Type}\t{Field}\t{Value}";
}

internal static class CtorValues
{
    /// <summary><c>xref ctor-values</c>: one row per (ctor's type, field), in type then field order.</summary>
    public static List<IRow> All(LoadedBuild b)
    {
        var rows = new List<IRow>();
        foreach (var t in b.Types.Where(t => !t.IsInterface).OrderBy(t => t.FullName, StringComparer.Ordinal))
        {
            var seen = new Dictionary<string, string?>(StringComparer.Ordinal);
            foreach (var ctor in t.Methods.Where(m => m.IsConstructor && !m.IsStatic && m.HasBody))
            foreach (var (field, value) in Stores(ctor))
                seen[field] = seen.TryGetValue(field, out var v) && v != value ? null : value;
            foreach (var (field, value) in seen.OrderBy(kv => kv.Key, StringComparer.Ordinal))
                if (value is not null) rows.Add(new CtorValueRow(t.FullName.Replace('/', '+'), field, value));
        }
        return rows;
    }

    /// <summary><c>ldarg.0; ldc.*; stfld</c> triples: (declaring type::field, value). A field stored twice keeps the last.</summary>
    private static IEnumerable<(string, string)> Stores(MethodDefinition ctor)
    {
        var ins = ctor.Body.Instructions;
        for (var i = 2; i < ins.Count; i++)
        {
            if (ins[i].OpCode.Code != Code.Stfld || ins[i - 2].OpCode.Code != Code.Ldarg_0) continue;
            if (ins[i].Operand is not FieldReference f || Literal(ins[i - 1], f.FieldType) is not { } v) continue;
            yield return ($"{f.DeclaringType.FullName.Replace('/', '+')}::{f.Name}", v);
        }
    }

    private static string? Literal(Instruction i, TypeReference ty)
    {
        var inv = CultureInfo.InvariantCulture;
        long? n = i.OpCode.Code switch
        {
            Code.Ldc_I4_M1 => -1,
            >= Code.Ldc_I4_0 and <= Code.Ldc_I4_8 => i.OpCode.Code - Code.Ldc_I4_0,
            Code.Ldc_I4_S => (sbyte)i.Operand,
            Code.Ldc_I4 => (int)i.Operand,
            Code.Ldc_I8 => (long)i.Operand,
            _ => null,
        };
        return (ty.FullName, i.OpCode.Code, n) switch
        {
            ("System.Single", Code.Ldc_R4, _) => $"\"0x{BitConverter.SingleToUInt32Bits((float)i.Operand):x8}\"",
            ("System.Boolean", _, { } b) => b != 0 ? "true" : "false",
            ("System.Single" or "System.Double", _, _) => null,
            ("System.UInt32", _, { } u) => ((uint)u).ToString(inv),
            (_, _, { } v) when ty.IsPrimitive || ty.Resolve()?.IsEnum == true => v.ToString(inv),
            _ => null,
        };
    }
}
