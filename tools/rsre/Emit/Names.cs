using System.Text;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>Rust identifiers for vanilla types, members and locals (DESIGN.md § Names).</summary>
internal static class Names
{
    private static readonly HashSet<string> Keywords =
    [
        "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in",
        "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "static", "struct", "trait", "true", "type", "unsafe",
        "use", "where", "while", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof", "unsized",
        "virtual", "yield", "try", "gen", "union",
    ];

    /// <summary><c>IOEntity+IOSlot</c> → <c>IOEntity_IOSlot</c>; <c>System.Collections.Generic.Queue&lt;IOEntity&gt;</c> → <c>Generic_Queue_IOEntity</c>.</summary>
    public static string Type(IType t)
    {
        if (t is ArrayType a) return "Arr_" + Type(a.ElementType);
        if (t is ByReferenceType r) return "Ref_" + Type(r.ElementType);
        var sb = new StringBuilder();
        var ns = t.Namespace;
        if (ns.Length > 0) sb.Append(ns[(ns.LastIndexOf('.') + 1)..]).Append('_');
        var chain = new List<IType>();
        for (var d = t; d is not null; d = d.DeclaringType) chain.Insert(0, d);
        sb.Append(string.Join("_", chain.Select(c => c.Name)));
        if (t.TypeArguments.Count > 0)
            foreach (var arg in t.TypeArguments) sb.Append('_').Append(Type(arg));
        return Ident(sb.ToString());
    }

    /// <summary>A C# identifier as Rust accepts it (keywords raw, compiler-generated characters folded).</summary>
    public static string Ident(string s)
    {
        var sb = new StringBuilder(s.Length);
        // non-ASCII letters (Ballistics' `θ`) trip the mixed-script lint: spelled by code point
        foreach (var c in s)
            if (char.IsAsciiLetterOrDigit(c) || c == '_') sb.Append(c);
            else if (char.IsLetterOrDigit(c)) sb.Append($"u{(int)c:x}");
            else sb.Append('_');
        var id = sb.ToString();
        if (id.Length == 0 || char.IsDigit(id[0])) id = "_" + id;
        if (id is "self" or "Self" or "crate" or "super" or "_") return id + "_";
        return Keywords.Contains(id) ? "r#" + id : id;
    }

    /// <summary>Trait member for method <paramref name="m"/>: <c>Type__Name[__P1_P2][__TArgs]</c>; overloads carry parameter types.</summary>
    public static string Method(IMethod m)
    {
        var owner = Type(m.DeclaringType);
        var name = m.Name switch { ".ctor" => "new", ".cctor" => "cctor", _ => m.Name };
        var sb = new StringBuilder(owner).Append("__").Append(Ident(name).Replace("r#", ""));
        var def = m.DeclaringTypeDefinition;
        if (def is not null && def.Methods.Count(o => o.Name == m.Name) > 1)
        {
            sb.Append("__");
            sb.Append(m.Parameters.Count == 0 ? "0" : string.Join("_", m.Parameters.Select(p => Type(p.Type))));
        }
        if (m.TypeArguments.Count > 0)
            sb.Append("__").Append(string.Join("_", m.TypeArguments.Select(Type)));
        return sb.ToString();
    }

    public static string Field(IField f) => Type(f.DeclaringType) + "__" + Ident(f.Name).Replace("r#", "");

    /// <summary>The emitted fn for a vanilla method (same mangle as its trait member, which a binding may route to it).</summary>
    public static string EmittedFn(IMethod m) => "emit_" + Method(m);

    /// <summary>Rust string literal.</summary>
    public static string Str(string s)
    {
        var sb = new StringBuilder("\"");
        foreach (var c in s)
            sb.Append(c switch
            {
                '"' => "\\\"",
                '\\' => "\\\\",
                '\n' => "\\n",
                '\r' => "\\r",
                '\t' => "\\t",
                _ when c < ' ' || char.IsSurrogate(c) => $"\\u{{{(int)c:x}}}",
                _ => c.ToString(),
            });
        return sb.Append('"').ToString();
    }
}
