using System.Text.RegularExpressions;
using Mono.Cecil;

namespace Rsre.Packet;

/// <summary>
/// <c>file:line</c> of a method's declaration in the build's ilspycmd project
/// (<c>out/decomp/&lt;build&gt;/src/&lt;assembly&gt;/&lt;Namespace&gt;/&lt;OuterType&gt;.cs</c>), found by text:
/// the declaration line of the name inside the type's own block, an overload picked by parameter count.
/// </summary>
internal sealed partial class DecompLines(string buildDir)
{
    private readonly Dictionary<string, string[]?> _files = new();

    public string? Find(MethodDefinition m)
    {
        var (rel, _, at) = Locate(m);
        return rel is null ? null : at is { } i ? $"{rel}:{i + 1}" : rel;
    }

    /// <summary>Lines from the declaration to its closing brace (or an expression body's <c>;</c>); null when not found.</summary>
    public int? BodyLines(MethodDefinition m)
    {
        if (Locate(m) is not (_, { } lines, { } start)) return null;
        var depth = 0;
        var opened = false;
        for (var i = start; i < lines.Length; i++)
        {
            var l = lines[i];
            if (!opened && l.Contains("=>") && l.TrimEnd().EndsWith(';')) return i - start + 1;
            depth += l.Count(c => c == '{') - l.Count(c => c == '}');
            opened |= l.Contains('{');
            if (opened && depth <= 0) return i - start + 1;
        }
        return null;
    }

    private (string? Rel, string[]? Lines, int? At) Locate(MethodDefinition m)
    {
        var outer = m.DeclaringType;
        while (outer.DeclaringType is not null) outer = outer.DeclaringType;
        var ns = string.IsNullOrEmpty(outer.Namespace) ? "" : outer.Namespace + "/";
        var rel = $"src/{m.Module.Assembly.Name.Name}/{ns}{StripArity(outer.Name)}.cs";
        if (Lines(rel) is not { } lines) return (null, null, null);

        var start = TypeStart(lines, m.DeclaringType);
        var name = m.IsConstructor ? StripArity(m.DeclaringType.Name) : m.Name;
        var prop = Regex.Match(m.Name, "^(get|set)_(.+)$");
        var pattern = prop.Success
            ? new Regex($@"\b{Regex.Escape(prop.Groups[2].Value)}\s*(\{{|=>|$)")
            : new Regex($@"^\s*[\w\[\]<>,.?\s()]*?\b{Regex.Escape(name)}\s*(<[^>]*>)?\s*\(");
        int? first = null;
        for (var i = start; i < lines.Length; i++)
        {
            if (i > start && TypeDecl().IsMatch(lines[i]) && Indent(lines[i]) <= Indent(lines[start])) break;
            if (!pattern.IsMatch(lines[i]) || IsUse(lines[i], prop.Success ? prop.Groups[2].Value : name)) continue;
            first ??= i;
            if (prop.Success || ParamCount(lines[i], name) == m.Parameters.Count) return (rel, lines, i);
        }
        return (rel, lines, first);
    }

    private string[]? Lines(string rel)
    {
        if (!_files.TryGetValue(rel, out var lines))
        {
            var path = Path.Combine(buildDir, rel);
            _files[rel] = lines = File.Exists(path) ? File.ReadAllLines(path) : null;
        }
        return lines;
    }

    /// <summary>The type's declaration line (searched inside its declaring type's), else that of the enclosing one.</summary>
    private static int TypeStart(string[] lines, TypeDefinition t)
    {
        var from = t.DeclaringType is null ? 0 : TypeStart(lines, t.DeclaringType);
        var decl = new Regex($@"\b(class|struct|interface|enum|record)\s+{Regex.Escape(StripArity(t.Name))}\b");
        for (var i = from; i < lines.Length; i++) if (decl.IsMatch(lines[i])) return i;
        return from;
    }

    private static int ParamCount(string line, string name)
    {
        var open = line.IndexOf('(', line.IndexOf(name, StringComparison.Ordinal));
        if (open < 0) return -1;
        int depth = 0, commas = 0, i = open;
        var any = false;
        for (; i < line.Length; i++)
        {
            var c = line[i];
            if (c is '(' or '<' or '[') depth++;
            else if (c is ')' or '>' or ']') { if (--depth == 0) break; }
            else if (c == ',' && depth == 1) commas++;
            else if (depth >= 1 && !char.IsWhiteSpace(c)) any = true;
        }
        return any ? commas + 1 : 0;
    }

    /// <summary>A use, not a declaration: a declaration has no <c>=</c>, <c>(</c> or keyword statement before the name.</summary>
    private static bool IsUse(string line, string name)
    {
        var t = line.TrimStart();
        var before = t[..Math.Max(0, t.IndexOf(name, StringComparison.Ordinal))];
        return t.StartsWith("//") || before.Contains('=') || before.Contains('(') || before.Contains('.') && !before.Contains(' ')
               || Regex.IsMatch(before, @"^(return|if|else|var|await|throw|case|yield|using)\b");
    }

    private static int Indent(string line) => line.Length - line.TrimStart().Length;

    private static string StripArity(string name) => name.Split('`')[0];

    [GeneratedRegex(@"\b(class|struct|interface|enum)\s+\w+")]
    private static partial Regex TypeDecl();
}
