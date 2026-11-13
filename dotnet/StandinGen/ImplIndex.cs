using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace StandinGen;

/// Members hand-written in the Impl dir (syntax only). The generator skips them and compiles the files in.
/// Types are keyed by Cecil full name (Ns.Outer`1/Inner); methods by name + normalized parameter types.
sealed partial class ImplIndex
{
    public readonly List<SyntaxTree> Trees = [];
    readonly HashSet<string> names = new(StringComparer.Ordinal);
    readonly HashSet<string> methods = new(StringComparer.Ordinal);
    readonly HashSet<string> methodNames = new(StringComparer.Ordinal);
    readonly HashSet<string> finals = new(StringComparer.Ordinal);

    static readonly Dictionary<string, string> Keywords = new()
    {
        ["Void"] = "void", ["Boolean"] = "bool", ["Char"] = "char", ["SByte"] = "sbyte", ["Byte"] = "byte",
        ["Int16"] = "short", ["UInt16"] = "ushort", ["Int32"] = "int", ["UInt32"] = "uint", ["Int64"] = "long",
        ["UInt64"] = "ulong", ["Single"] = "float", ["Double"] = "double", ["Decimal"] = "decimal",
        ["String"] = "string", ["Object"] = "object",
    };

    [GeneratedRegex(@"(@?[A-Za-z_]\w*\.)+")]
    private static partial Regex Qualifier();

    [GeneratedRegex(@"\b[A-Z][A-Za-z0-9]*\b")]
    private static partial Regex Word();

    public static ImplIndex Load(string dir, CSharpParseOptions po)
    {
        var x = new ImplIndex();
        foreach (var f in Directory.GetFiles(dir, "*.cs", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
        {
            var t = CSharpSyntaxTree.ParseText(File.ReadAllText(f), po, f);
            x.Trees.Add(t);
            x.Walk(t.GetCompilationUnitRoot().Members, "", null);
        }
        return x;
    }

    public bool HasName(string type, string name) => names.Contains(type + "|" + name);

    /// Any hand-written member of this name (any overload; accessors by property name).
    public bool HasAny(string type, string name) => names.Contains(type + "|" + name) || methodNames.Contains(type + "|" + name);

    public bool HasMethod(string type, string name, IEnumerable<string> norm) =>
        methods.Contains(type + "|" + name + "|" + string.Join(",", norm));

    public static string NormType(string s)
    {
        s = Qualifier().Replace(s.Replace("global::", "").Replace(" ", ""), "").Replace("@", "");
        return Word().Replace(s, m => Keywords.GetValueOrDefault(m.Value, m.Value));
    }

    public static string NormParam(string mod, string type) => mod + NormType(type);

    void Walk(SyntaxList<MemberDeclarationSyntax> members, string ns, string? parent)
    {
        foreach (var m in members)
        {
            switch (m)
            {
                case BaseNamespaceDeclarationSyntax n:
                    Walk(n.Members, ns.Length == 0 ? n.Name.ToString() : ns + "." + n.Name, null);
                    break;
                case TypeDeclarationSyntax t:
                    var own = t.Identifier.Text + (t.TypeParameterList is { Parameters.Count: > 0 } tp ? "`" + tp.Parameters.Count : "");
                    var key = parent != null ? parent + "/" + own : ns.Length == 0 ? own : ns + "." + own;
                    foreach (var member in t.Members) Member(key, member);
                    Walk(t.Members, ns, key);
                    break;
            }
        }
    }

    void Member(string type, MemberDeclarationSyntax m)
    {
        switch (m)
        {
            // Explicit interface members are keyed "~Name" without the interface: one impl displaces every
            // generated explicit member of that name and parameters.
            case MethodDeclarationSyntax md:
                var mkey = AddMethod(type, (md.ExplicitInterfaceSpecifier == null ? "" : "~") + md.Identifier.Text, md.ParameterList, IsFinal(md));
                if (md.ExplicitInterfaceSpecifier == null && IsPlain(md.Modifiers)) Declared(mkey, md);
                break;
            case PropertyDeclarationSyntax p when p.ExplicitInterfaceSpecifier != null: names.Add(type + "|~" + p.Identifier.Text); break;
            case PropertyDeclarationSyntax p when IsPlain(p.Modifiers): names.Add(type + "|" + p.Identifier.Text); Declared(type + "|" + p.Identifier.Text, p); break;
            case ConstructorDeclarationSyntax cd when !cd.Modifiers.Any(SyntaxKind.StaticKeyword): AddMethod(type, ".ctor", cd.ParameterList); break;
            case OperatorDeclarationSyntax od:
                var arity = od.ParameterList.Parameters.Count;
                var op = Meta.Operators.FirstOrDefault(kv => kv.Value == od.OperatorToken.Text && Meta.UnaryOperators.Contains(kv.Key) == (arity == 1)).Key;
                if (op != null) AddMethod(type, op, od.ParameterList);
                break;
            case ConversionOperatorDeclarationSyntax cv:
                AddMethod(type, cv.ImplicitOrExplicitKeyword.IsKind(SyntaxKind.ImplicitKeyword) ? "op_Implicit" : "op_Explicit", cv.ParameterList);
                break;
            case IndexerDeclarationSyntax ix when ix.ExplicitInterfaceSpecifier == null: AddMethod(type, "this", ix.ParameterList); break;
            case PropertyDeclarationSyntax p when p.ExplicitInterfaceSpecifier == null: names.Add(type + "|" + p.Identifier.Text); break;
            case EventDeclarationSyntax e when e.ExplicitInterfaceSpecifier == null: names.Add(type + "|" + e.Identifier.Text); break;
            case BaseFieldDeclarationSyntax f:
                foreach (var v in f.Declaration.Variables) names.Add(type + "|" + v.Identifier.Text);
                break;
        }
    }

    string AddMethod(string type, string name, BaseParameterListSyntax ps, bool final = false)
    {
        var norm = ps.Parameters.Select(p =>
        {
            var mod = p.Modifiers.Any(SyntaxKind.RefKeyword) ? "ref " : p.Modifiers.Any(SyntaxKind.OutKeyword) ? "out "
                : p.Modifiers.Any(SyntaxKind.InKeyword) ? "in " : "";
            return NormParam(mod, p.Type?.ToString() ?? "");
        });
        var key = type + "|" + name + "|" + string.Join(",", norm);
        methods.Add(key);
        methodNames.Add(type + "|" + name);
        if (final) finals.Add(key);
        return key;
    }

    static bool IsFinal(MethodDeclarationSyntax md) =>
        md.ExplicitInterfaceSpecifier == null && !md.Modifiers.Any(k => k.IsKind(SyntaxKind.VirtualKeyword) || k.IsKind(SyntaxKind.OverrideKeyword)
            || k.IsKind(SyntaxKind.AbstractKeyword) || k.IsKind(SyntaxKind.StaticKeyword));

    /// No modifier that fixes virtual-ness: ImplVirtual may give it vanilla's.
    static bool IsPlain(SyntaxTokenList mods) => !mods.Any(k => k.IsKind(SyntaxKind.VirtualKeyword) || k.IsKind(SyntaxKind.OverrideKeyword)
        || k.IsKind(SyntaxKind.AbstractKeyword) || k.IsKind(SyntaxKind.StaticKeyword) || k.IsKind(SyntaxKind.SealedKeyword)
        || k.IsKind(SyntaxKind.NewKeyword));

    /// A non-virtual impl of a vanilla virtual method: it serves the whole hierarchy, so overrides are dropped.
    public bool IsFinal(string type, string name, IEnumerable<string> norm) =>
        finals.Contains(type + "|" + name + "|" + string.Join(",", norm));
}
