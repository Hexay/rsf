using System.Globalization;
using System.Text.Json;

namespace Rsre.Emit;

/// <summary>
/// A convar-backed static's C# initialiser as a Rust literal, from <c>out/truth/&lt;build&gt;/convars.json</c>
/// (<c>source</c> → <c>defaultValue</c>): field_bind.rs reads the live convar and falls back to it, as hand ports do
/// (a world with no <c>ConsoleVars</c> entry, e.g. a unit fixture). No file, no defaults.
/// </summary>
internal sealed class ConvarDefaults
{
    private readonly Dictionary<string, (string Type, string Value)> _bySource = new(StringComparer.Ordinal);

    public static ConvarDefaults Load(string repo, string build)
    {
        var d = new ConvarDefaults();
        var path = Path.Combine(repo, "out", "truth", build, "convars.json");
        if (!File.Exists(path)) return d;
        using var doc = JsonDocument.Parse(File.ReadAllText(path));
        foreach (var v in doc.RootElement.EnumerateArray())
        {
            if (!v.TryGetProperty("variable", out var isVar) || !isVar.GetBoolean()) continue;
            if (v.TryGetProperty("source", out var s) && s.GetString() is { } src
                && v.TryGetProperty("defaultValue", out var dv) && dv.GetString() is { } value)
                d._bySource[src] = (v.GetProperty("type").GetString() ?? "", value);
        }
        return d;
    }

    /// <summary>The default of static <paramref name="path"/> (or its property form, <c>T._x</c> → <c>T.x</c>) as a <paramref name="ret"/> literal.</summary>
    public string? Literal(string path, string ret)
    {
        if (!_bySource.TryGetValue(path, out var c) && !_bySource.TryGetValue(PropertyForm(path), out c)) return null;
        var inv = CultureInfo.InvariantCulture;
        return (c.Type, ret) switch
        {
            ("Single", "f32") when float.TryParse(c.Value, NumberStyles.Float, inv, out var f) && float.IsFinite(f) => $"f32::from_bits(0x{BitConverter.SingleToUInt32Bits(f):x8})",
            ("Int32", "i32") when int.TryParse(c.Value, NumberStyles.Integer, inv, out var i) => $"{i}i32",
            ("Boolean", "bool") when bool.TryParse(c.Value, out var b) => b ? "true" : "false",
            _ => null,
        };
    }

    private static string PropertyForm(string path)
    {
        var dot = path.LastIndexOf('.');
        return dot >= 0 && path.Length > dot + 2 && path[dot + 1] == '_' ? path[..(dot + 1)] + path[(dot + 2)..] : path;
    }
}
