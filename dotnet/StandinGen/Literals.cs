using System.Globalization;
using Microsoft.CodeAnalysis.CSharp;
using Mono.Cecil;

namespace StandinGen;

/// C# literals for metadata constants (const fields, enum members, optional-parameter defaults).
static class Literals
{
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;

    public static string? Of(object? v, TypeReference target, TypeNames tn, TypeSelection sel)
    {
        if (v == null) return "default";
        if (Primitive(v) is not { } lit) return null;
        if (sel.Resolve(target) is not { IsEnum: true }) return lit;
        return tn.Render(target) is { } e ? $"({e})({lit})" : null;
    }

    public static string? Primitive(object v) => v switch
    {
        bool b => b ? "true" : "false",
        string s => SymbolDisplay.FormatLiteral(s, true),
        char c => SymbolDisplay.FormatLiteral(c, true),
        float f => float.IsNaN(f) ? "float.NaN" : float.IsPositiveInfinity(f) ? "float.PositiveInfinity"
            : float.IsNegativeInfinity(f) ? "float.NegativeInfinity" : f.ToString("R", Inv) + "f",
        double d => double.IsNaN(d) ? "double.NaN" : double.IsPositiveInfinity(d) ? "double.PositiveInfinity"
            : double.IsNegativeInfinity(d) ? "double.NegativeInfinity" : d.ToString("R", Inv) + "d",
        decimal m => m.ToString(Inv) + "m",
        sbyte or byte or short or ushort or int => Convert.ToString(v, Inv),
        uint u => u.ToString(Inv) + "u",
        long l => l.ToString(Inv) + "L",
        ulong ul => ul.ToString(Inv) + "UL",
        _ => null,
    };
}
