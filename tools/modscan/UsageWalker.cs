using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace Modscan;

/// Records every non-source API item a mod binds to, plus writes, reflection and implemented Oxide hooks.
public sealed class UsageWalker(Compilation comp, ModRecord rec, HookCatalog hooks)
{
    static readonly HashSet<string> ReflectionTypes =
        ["System.Type", "System.Activator", "System.Delegate", "HarmonyLib.AccessTools", "HarmonyLib.Traverse",
         "Harmony.AccessTools", "Harmony.Traverse"];

    public void Walk()
    {
        foreach (var tree in comp.SyntaxTrees)
        {
            var model = comp.GetSemanticModel(tree);
            foreach (var node in tree.GetRoot().DescendantNodes())
            {
                switch (node)
                {
                    case SimpleNameSyntax name: Bind(model, name, Target(name)); break;
                    case BaseObjectCreationExpressionSyntax or ElementAccessExpressionSyntax: Bind(model, node, (ExpressionSyntax)node); break;
                    case MethodDeclarationSyntax md: Declared(model, md); break;
                }
                if (node is InvocationExpressionSyntax inv) Reflection(model, inv);
            }
        }
    }

    /// The expression whose position decides read vs write: `a.b` for the name `b`, else the name itself.
    static ExpressionSyntax Target(SimpleNameSyntax name) => name.Parent switch
    {
        MemberAccessExpressionSyntax ma when ma.Name == name => ma,
        MemberBindingExpressionSyntax mb => mb,
        _ => name,
    };

    void Bind(SemanticModel model, SyntaxNode node, ExpressionSyntax target)
    {
        var info = model.GetSymbolInfo(node);
        var raw = info.Symbol ?? info.CandidateSymbols.FirstOrDefault();
        var sym = Layers.Normalize(raw);
        if (sym == null) return;
        var asm = Layers.AssemblyOf(sym);
        if (asm == null || SymbolEqualityComparer.Default.Equals(asm, comp.Assembly)) return;
        string key = Layers.Key(sym);
        if (!rec.Uses.TryGetValue(key, out var use))
            rec.Uses[key] = use = new Use { Layer = Layers.Classify(asm.Name), Kind = Layers.KindOf(sym) };
        use.Refs++;
        if (info.CandidateReason == CandidateReason.Inaccessible) use.Inaccessible = true;
        if (sym is IFieldSymbol or IPropertySymbol)
        {
            var w = WriteKind(target);
            if (w == Write.Assign && sym is IFieldSymbol) use.FieldWrites++;
            else if (w == Write.Assign) use.PropertySets++;
            else if (w == Write.RefOut) use.RefOut++;
        }
        if (key == "System.Reflection.BindingFlags::NonPublic") rec.NonPublicFlags++;
    }

    enum Write { None, Assign, RefOut }

    static Write WriteKind(ExpressionSyntax e)
    {
        while (e.Parent is ParenthesizedExpressionSyntax p) e = p;
        return e.Parent switch
        {
            AssignmentExpressionSyntax a when a.Left == e => Write.Assign,
            PrefixUnaryExpressionSyntax u when u.IsKind(SyntaxKind.PreIncrementExpression) || u.IsKind(SyntaxKind.PreDecrementExpression) => Write.Assign,
            PostfixUnaryExpressionSyntax u when !u.IsKind(SyntaxKind.SuppressNullableWarningExpression) => Write.Assign,
            ArgumentSyntax arg when !arg.RefKindKeyword.IsKind(SyntaxKind.None) && !arg.RefKindKeyword.IsKind(SyntaxKind.InKeyword) => Write.RefOut,
            _ => Write.None,
        };
    }

    /// Hook implementations (methods named after a hook on a Plugin subclass) and overrides of Oxide virtuals.
    void Declared(SemanticModel model, MethodDeclarationSyntax md)
    {
        if (model.GetDeclaredSymbol(md) is not IMethodSymbol m || !IsPlugin(m.ContainingType)) return;
        if (m.OverriddenMethod is { } baseM && Layers.AssemblyOf(baseM) is { } asm && Layers.Classify(asm.Name) == Layer.Oxide)
        {
            string key = Layers.Key(baseM.OriginalDefinition);
            if (!rec.Uses.TryGetValue(key, out var use)) rec.Uses[key] = use = new Use { Layer = Layer.Oxide, Kind = "override" };
            use.Refs++;
        }
        if (m.ContainingType.ContainingType == null && hooks.Hooks.ContainsKey(m.Name) && rec.Hooks.All(h => h.Name != m.Name))
            rec.Hooks.Add(new HookImpl(m.Name, "name"));
        foreach (var attr in m.GetAttributes().Where(a => a.AttributeClass?.Name == "HookMethodAttribute"))
            if (attr.ConstructorArguments.FirstOrDefault().Value is string hn && rec.Hooks.All(h => h.Name != hn))
                rec.Hooks.Add(new HookImpl(hn, "attribute"));
    }

    public static bool IsPlugin(INamedTypeSymbol? t)
    {
        for (; t != null; t = t.BaseType)
            if (t.ToDisplayString() == "Oxide.Core.Plugins.Plugin") return true;
        return false;
    }

    void Reflection(SemanticModel model, InvocationExpressionSyntax inv)
    {
        if (model.GetSymbolInfo(inv).Symbol is not IMethodSymbol m) return;
        m = m.ReducedFrom ?? m;
        string owner = m.ContainingType.OriginalDefinition.ToDisplayString();
        bool isReflection = ReflectionTypes.Contains(owner) || owner.StartsWith("System.Reflection.");
        if (!isReflection || m.Name is "GetType" or "ToString" or "Equals" or "GetHashCode" or "op_Equality" or "op_Inequality") return;
        if (owner == "System.Type" && m.Name is "IsAssignableFrom" or "IsSubclassOf" or "IsInstanceOfType" or "get_Name" or "get_FullName") return;
        ITypeSymbol? targetType = null;
        string? member = null;
        if (inv.Expression is MemberAccessExpressionSyntax ma) targetType = TypeOfExpr(model, ma.Expression);
        foreach (var arg in inv.ArgumentList.Arguments)
        {
            targetType ??= TypeOfExpr(model, arg.Expression);
            if (member == null && model.GetConstantValue(arg.Expression) is { HasValue: true, Value: string s }) member = s;
        }
        string? target = targetType == null ? null : Layers.TypeKey(targetType) + (member != null ? "::" + member : "");
        Layer? layer = targetType == null ? null
            : targetType.ContainingAssembly is { } a && !SymbolEqualityComparer.Default.Equals(a, comp.Assembly) ? Layers.Classify(a.Name) : null;
        rec.Reflection.Add(new ReflectionUse($"{owner}::{m.Name}", target ?? (member != null ? "?::" + member : null), layer));
    }

    /// typeof(X) → X; obj.GetType() → static type of obj; null otherwise.
    static ITypeSymbol? TypeOfExpr(SemanticModel model, ExpressionSyntax e) => e switch
    {
        TypeOfExpressionSyntax t => model.GetTypeInfo(t.Type).Type,
        InvocationExpressionSyntax { Expression: MemberAccessExpressionSyntax { Name.Identifier.Text: "GetType" } ma, ArgumentList.Arguments.Count: 0 }
            => model.GetTypeInfo(ma.Expression).Type,
        _ => null,
    };
}
