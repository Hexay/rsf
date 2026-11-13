using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Mono.Cecil;
using SF = Microsoft.CodeAnalysis.CSharp.SyntaxFactory;

namespace StandinGen;

/// An impl written without virtual/override still drops vanilla's overrides (IsFinal), but its declaration
/// gets vanilla's virtual-ness, so a plugin class overriding it (Spawn) compiles.
sealed partial class ImplIndex
{
    readonly Dictionary<string, List<MemberDeclarationSyntax>> plain = new(StringComparer.Ordinal);
    readonly Dictionary<MemberDeclarationSyntax, SyntaxKind[]> wanted = [];

    void Declared(string key, MemberDeclarationSyntax decl)
    {
        if (!plain.TryGetValue(key, out var l)) plain[key] = l = [];
        l.Add(decl);
    }

    /// Vanilla's method (or property accessor) that the impl keyed `key` displaces.
    public void Displaces(string key, MethodDefinition m)
    {
        if (!plain.TryGetValue(key, out var decls) || Modifiers(m) is not { } mods) return;
        foreach (var d in decls) wanted[d] = mods;
    }

    public void Displaces(string type, string name, IEnumerable<string> norm, MethodDefinition m) =>
        Displaces(type + "|" + name + "|" + string.Join(",", norm), m);

    /// A property impl without virtual/override: vanilla overrides of it are dropped, as for IsFinal methods.
    public bool IsPlainProperty(string type, string name) =>
        plain.TryGetValue(type + "|" + name, out var l) && l[0] is PropertyDeclarationSyntax;

    static SyntaxKind[]? Modifiers(MethodDefinition m) =>
        m.IsStatic || !m.IsVirtual || m.IsNewSlot && m.IsFinal && !m.IsAbstract ? null
        : m.IsNewSlot ? [SyntaxKind.VirtualKeyword]
        : m.IsFinal ? [SyntaxKind.SealedKeyword, SyntaxKind.OverrideKeyword] : [SyntaxKind.OverrideKeyword];

    /// Rewrites the impl trees; returns `Type.Member: modifiers` per changed declaration.
    public List<string> ApplyVirtual()
    {
        var changed = new List<string>();
        for (int i = 0; i < Trees.Count; i++)
        {
            var root = Trees[i].GetRoot();
            var nodes = root.DescendantNodes().OfType<MemberDeclarationSyntax>().Where(wanted.ContainsKey).ToList();
            if (nodes.Count == 0) continue;
            root = root.ReplaceNodes(nodes, (o, n) =>
            {
                var mods = wanted[o];
                changed.Add($"{Owner(o)}.{Name(o)}: {string.Join(" ", mods.Select(SF.Token).Select(t => t.Text))}");
                return n.AddModifiers(mods.Select(k => SF.Token(k).WithTrailingTrivia(SF.Space)).ToArray());
            });
            Trees[i] = Trees[i].WithRootAndOptions(root, Trees[i].Options);
        }
        changed.Sort(StringComparer.Ordinal);
        return changed;
    }

    static string Owner(SyntaxNode n) => (n.Parent as BaseTypeDeclarationSyntax)?.Identifier.Text ?? "?";

    static string Name(MemberDeclarationSyntax n) => n switch
    {
        MethodDeclarationSyntax m => m.Identifier.Text,
        PropertyDeclarationSyntax p => p.Identifier.Text,
        _ => "?",
    };
}
