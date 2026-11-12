using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace Modscan;

/// Harmony patches: attribute-declared ([HarmonyPatch] classes) and manual harmony.Patch(...) calls.
public sealed class HarmonyScan(Compilation comp, ModRecord rec)
{
    static readonly string[] Kinds = ["Prefix", "Postfix", "Transpiler", "Finalizer", "ReversePatch"];
    readonly List<(IMethodSymbol Method, string Kind)> unattributed = [];
    readonly HashSet<IMethodSymbol> consumed = new(SymbolEqualityComparer.Default);
    bool dataDriven;

    public void Scan()
    {
        foreach (var tree in comp.SyntaxTrees)
        {
            var model = comp.GetSemanticModel(tree);
            foreach (var node in tree.GetRoot().DescendantNodes())
            {
                if (node is ClassDeclarationSyntax cd) AttributePatches(model, cd);
                else if (node is InvocationExpressionSyntax inv) ManualPatch(model, inv);
            }
        }
        FlushDataDriven();
    }

    // Matched on syntax, not symbols: Oxide-hosted plugins still use Harmony 1, which the server no longer ships.
    static IEnumerable<AttributeSyntax> Attrs(SyntaxList<AttributeListSyntax> lists, string name) =>
        lists.SelectMany(l => l.Attributes).Where(a =>
        {
            string n = a.Name is QualifiedNameSyntax q ? q.Right.Identifier.Text : a.Name.ToString();
            return n == name || n == name + "Attribute";
        });

    void AttributePatches(SemanticModel model, ClassDeclarationSyntax cd)
    {
        var classAttrs = Attrs(cd.AttributeLists, "HarmonyPatch").ToList();
        var methods = cd.Members.OfType<MethodDeclarationSyntax>().ToList();
        bool dynamicTarget = methods.Any(m => m.Identifier.Text is "TargetMethod" or "TargetMethods"
            || Attrs(m.AttributeLists, "HarmonyTargetMethod").Any() || Attrs(m.AttributeLists, "HarmonyTargetMethods").Any());
        foreach (var md in methods)
        {
            string? kind = Kinds.FirstOrDefault(k => md.Identifier.Text == k || Attrs(md.AttributeLists, "Harmony" + k).Any());
            if (kind == null || model.GetDeclaredSymbol(md) is not IMethodSymbol m) continue;
            var attrs = classAttrs.Concat(Attrs(md.AttributeLists, "HarmonyPatch")).ToList();
            if (attrs.Count == 0 && !dynamicTarget) { unattributed.Add((m, kind)); continue; }
            var p = new Patch { Kind = kind, Style = "attribute" };
            if (dynamicTarget) p.Target = "<TargetMethod>";
            else ResolveAttrTarget(model, attrs, p);
            Flags(m, p);
            rec.Patches.Add(p);
        }
    }

    void ResolveAttrTarget(SemanticModel model, List<AttributeSyntax> attrs, Patch p)
    {
        INamedTypeSymbol? t = null;
        string? method = null, methodType = null;
        foreach (var e in attrs.SelectMany(a => a.ArgumentList?.Arguments ?? default).Select(a => a.Expression))
        {
            if (e is TypeOfExpressionSyntax to) t ??= model.GetTypeInfo(to.Type).Type as INamedTypeSymbol;
            else if (e is MemberAccessExpressionSyntax { Expression: var lhs } ma && lhs.ToString().EndsWith("MethodType"))
                methodType = ma.Name.Identifier.Text;
            else if (model.GetConstantValue(e) is { HasValue: true, Value: string s }) method ??= s;
            else if (e is InvocationExpressionSyntax { Expression: IdentifierNameSyntax { Identifier.Text: "nameof" } } nameOf)
                method ??= nameOf.ArgumentList.Arguments[0].Expression.ToString().Split('.')[^1];
        }
        SetTarget(p, t, methodType switch { "Getter" => "get_" + method, "Setter" => "set_" + method, "Constructor" => ".ctor", _ => method });
    }


    void SetTarget(Patch p, INamedTypeSymbol? t, string? method)
    {
        p.Target = $"{(t == null ? "?" : Layers.TypeKey(t))}::{method ?? "?"}";
        if (t == null || method == null) return;
        p.TargetLayer = Layers.Classify(t.ContainingAssembly.Name);
        for (var cur = t; cur != null && !p.TargetExists; cur = cur.BaseType)
            p.TargetExists = method == ".ctor" ? cur.InstanceConstructors.Length > 0 : cur.GetMembers(method).Length > 0;
    }

    static void Flags(IMethodSymbol m, Patch p)
    {
        p.PrefixSkips = p.Kind == "Prefix" && m.ReturnType.SpecialType == SpecialType.System_Boolean;
        p.UsesResult = m.Parameters.Any(x => x.Name == "__result");
        p.RefArgs = m.Parameters.Any(x => !x.Name.StartsWith("__") && x.RefKind == RefKind.Ref);
        p.PrivateFieldInjections = m.Parameters.Count(x => x.Name.StartsWith("___"));
    }

    void ManualPatch(SemanticModel model, InvocationExpressionSyntax inv)
    {
        if (model.GetSymbolInfo(inv).Symbol is not IMethodSymbol { Name: "Patch" } m) return;
        if (m.ContainingType.Name is not ("Harmony" or "HarmonyInstance") || inv.ArgumentList.Arguments.Count == 0) return;
        var args = inv.ArgumentList.Arguments;
        var (t, method) = ResolveOriginal(model, args[0].Expression);
        string[] positional = ["", "prefix", "postfix", "transpiler", "finalizer"];
        for (int i = 1; i < args.Count; i++)
        {
            string slot = args[i].NameColon?.Name.Identifier.Text ?? (i < positional.Length ? positional[i] : "");
            if (slot == "" || IsNull(args[i].Expression)) continue;
            var pm = PatchMethod(model, args[i].Expression);
            if (t == null && pm == null) { dataDriven = true; continue; }
            var p = new Patch { Kind = char.ToUpper(slot[0]) + slot[1..], Style = "manual" };
            SetTarget(p, t, method);
            if (pm != null) { Flags(pm, p); consumed.Add(pm); }
            rec.Patches.Add(p);
        }
    }

    static bool IsNull(ExpressionSyntax e) => e switch
    {
        LiteralExpressionSyntax => true,
        CastExpressionSyntax c => IsNull(c.Expression),
        _ => false,
    };

    /// A Patch(...) call fed from a table (neither original nor patch method static) hides its patches; the
    /// unattributed Prefix/Postfix/... methods in the mod are then counted as its patches, target unknown.
    void FlushDataDriven()
    {
        if (!dataDriven) return;
        foreach (var (m, kind) in unattributed.Where(u => !consumed.Contains(u.Method)))
        {
            var p = new Patch { Kind = kind, Style = "data-driven", Target = "<data-driven>" };
            Flags(m, p);
            rec.Patches.Add(p);
        }
    }

    /// AccessTools.Method(typeof(T), "m") / typeof(T).GetMethod("m") / AccessTools.PropertyGetter(...) → (T, m).
    static (INamedTypeSymbol?, string?) ResolveOriginal(SemanticModel model, ExpressionSyntax e)
    {
        if (e is not InvocationExpressionSyntax call || model.GetSymbolInfo(call).Symbol is not IMethodSymbol m) return (null, null);
        INamedTypeSymbol? t = null;
        string? name = null;
        if (call.Expression is MemberAccessExpressionSyntax { Expression: TypeOfExpressionSyntax recv })
            t = model.GetTypeInfo(recv.Type).Type as INamedTypeSymbol;
        foreach (var a in call.ArgumentList.Arguments)
        {
            if (a.Expression is TypeOfExpressionSyntax to) t ??= model.GetTypeInfo(to.Type).Type as INamedTypeSymbol;
            else if (model.GetConstantValue(a.Expression) is { HasValue: true, Value: string s }) name ??= s;
        }
        if (t == null && name?.IndexOf(':') is int colon and > 0)
            (t, name) = (model.Compilation.GetTypeByMetadataName(name[..colon]), name[(colon + 1)..]);
        if (m.Name.Contains("Constructor")) name = ".ctor";
        else if (m.Name.Contains("Getter") && name != null) name = "get_" + name;
        else if (m.Name.Contains("Setter") && name != null) name = "set_" + name;
        return (t, name);
    }

    /// new HarmonyMethod(typeof(X), "M") / new HarmonyMethod(AccessTools.Method(...)) → the patch method symbol.
    static IMethodSymbol? PatchMethod(SemanticModel model, ExpressionSyntax e)
    {
        if (e is not BaseObjectCreationExpressionSyntax { ArgumentList: { } al }) return null;
        var first = al.Arguments.FirstOrDefault()?.Expression;
        var (t, name) = first is InvocationExpressionSyntax ? ResolveOriginal(model, first)
            : (al.Arguments.Count > 1 && first is TypeOfExpressionSyntax to
                ? (model.GetTypeInfo(to.Type).Type as INamedTypeSymbol, model.GetConstantValue(al.Arguments[1].Expression).Value as string)
                : (null, null));
        return t?.GetMembers(name ?? "").OfType<IMethodSymbol>().FirstOrDefault();
    }
}
