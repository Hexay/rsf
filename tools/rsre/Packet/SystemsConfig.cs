using System.Text.RegularExpressions;

namespace Rsre.Packet;

/// <summary>One <c>[[system]]</c> of data/systems.toml.</summary>
internal sealed record SystemDef(string Name, string[] Types, string[] Entries, string[] Convars, string[] Exclude);

/// <summary>A <c>[[pin]]</c>: a replay pin section and the vanilla methods whose results it feeds ours.</summary>
internal sealed record PinDef(string Name, string[] Methods);

/// <summary>data/systems.toml (format in its header comment) and the pins of the pins.toml beside it.</summary>
internal sealed record SystemsConfig(int Depth, string[] Shared, string[] EntryMethods, List<SystemDef> Systems, List<PinDef> Pins)
{
    public static SystemsConfig Load(string path)
    {
        var doc = MiniToml.Parse(File.ReadAllText(path));
        var closure = doc.Tables.GetValueOrDefault("closure") ?? new Dictionary<string, object>();
        var pinsPath = Path.Combine(Path.GetDirectoryName(Path.GetFullPath(path))!, "pins.toml");
        var pins = File.Exists(pinsPath) ? MiniToml.Parse(File.ReadAllText(pinsPath)).Tables.GetValueOrDefault("pins") : null;
        return new SystemsConfig(
            closure.TryGetValue("depth", out var d) ? Convert.ToInt32(d) : 4,
            Strings(closure, "shared"), Strings(closure, "entry_methods"),
            doc.Arrays.GetValueOrDefault("system", []).Select(t => new SystemDef(
                (string)t["name"], Strings(t, "types"), Strings(t, "entries"), Strings(t, "convars"), Strings(t, "exclude"))).ToList(),
            (pins ?? new Dictionary<string, object>()).Select(kv => new PinDef(kv.Key.Trim('"'), ((List<string>)kv.Value).ToArray())).ToList());
    }

    private static string[] Strings(Dictionary<string, object> t, string key) =>
        t.TryGetValue(key, out var v) ? ((List<string>)v).ToArray() : [];
}

/// <summary>
/// <c>Type.Method</c> globs: <c>*</c> = any run of characters; the type part matches a full dotted
/// name or any trailing part of it (<c>BaseEntity.Send*</c> matches <c>BaseEntity::SendNetworkUpdate</c>).
/// </summary>
internal sealed class Globs
{
    private readonly Regex? _re;

    public Globs(IEnumerable<string> patterns)
    {
        var alts = patterns.Select(p => @"(?:^|\.)" + Regex.Escape(p).Replace(@"\*", ".*") + "$").ToList();
        _re = alts.Count == 0 ? null : new Regex(string.Join("|", alts), RegexOptions.Compiled);
    }

    /// <param name="dotted">The method as <c>Ns.Outer.Inner.Method</c>.</param>
    public bool Match(string dotted) => _re is not null && _re.IsMatch(dotted);
}

/// <summary>
/// The TOML subset systems.toml uses: <c>[table]</c>, <c>[[array.of.tables]]</c>, <c>key = "s"</c>,
/// <c>key = 12</c>, <c>key = ["a", "b"]</c> (arrays may span lines), <c>#</c> comments.
/// </summary>
internal sealed class MiniToml
{
    public Dictionary<string, Dictionary<string, object>> Tables { get; } = new();
    public Dictionary<string, List<Dictionary<string, object>>> Arrays { get; } = new();

    private static readonly Regex Str = new("\"((?:[^\"\\\\]|\\\\.)*)\"", RegexOptions.Compiled);

    public static MiniToml Parse(string text)
    {
        var doc = new MiniToml();
        var cur = new Dictionary<string, object>();
        var lines = text.Split('\n').Select(StripComment).ToList();
        for (var i = 0; i < lines.Count; i++)
        {
            var line = lines[i].Trim();
            if (line.Length == 0) continue;
            if (line.StartsWith("[["))
            {
                var name = line.Trim('[', ']', ' ');
                if (!doc.Arrays.TryGetValue(name, out var list)) doc.Arrays[name] = list = new();
                list.Add(cur = new Dictionary<string, object>());
                continue;
            }
            if (line.StartsWith('['))
            {
                doc.Tables[line.Trim('[', ']', ' ')] = cur = new Dictionary<string, object>();
                continue;
            }
            var eq = line.IndexOf('=');
            if (eq < 0) throw new InvalidDataException($"systems.toml:{i + 1}: expected key = value");
            var key = line[..eq].Trim();
            var value = line[(eq + 1)..].Trim();
            if (value.StartsWith('['))
            {
                while (!value.Contains(']') && i + 1 < lines.Count) value += " " + lines[++i].Trim();
                cur[key] = Str.Matches(value).Select(m => Regex.Unescape(m.Groups[1].Value)).ToList();
            }
            else if (value.StartsWith('"')) cur[key] = Regex.Unescape(Str.Match(value).Groups[1].Value);
            else cur[key] = long.Parse(value, System.Globalization.CultureInfo.InvariantCulture);
        }
        return doc;
    }

    /// <summary>Drops a <c>#</c> comment that is outside a string.</summary>
    private static string StripComment(string line)
    {
        var inStr = false;
        for (var i = 0; i < line.Length; i++)
        {
            if (line[i] == '"' && (i == 0 || line[i - 1] != '\\')) inStr = !inStr;
            else if (line[i] == '#' && !inStr) return line[..i];
        }
        return line;
    }
}
