using System.Text.RegularExpressions;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

internal interface IRow
{
    string Text();
}

/// <summary>A reference from <see cref="From"/> (the owning method key) to <see cref="To"/>.</summary>
internal sealed record RefRow(string From, string To, string Op, int Count) : IRow
{
    public string Text() => $"{From}  -> {To}  [{Op}{(Count > 1 ? " x" + Count : "")}]";
}

internal sealed record TypeRow(string Type, string Base, int Depth, string Assembly) : IRow
{
    public string Text() => $"{new string(' ', 2 * (Depth - 1))}{Type}  : {Base}  [{Assembly}]";
}

internal sealed record StringRow(string Method, string Value) : IRow
{
    public string Text() => $"{Method}  \"{Value}\"";
}

/// <summary><c>rsre xref</c>: Cecil queries over a build. Sites inside lambdas count as their owner's (README § xref).</summary>
internal static class Xref
{
    private static bool IsCall(OpCode op) => op.Code is Code.Call or Code.Callvirt or Code.Newobj or Code.Ldftn or Code.Ldvirtftn;

    public static List<IRow> Callers(LoadedBuild b, MemberQuery q)
    {
        var rows = new List<RefRow>();
        foreach (var (method, ins) in Instructions(b))
        {
            if (!IsCall(ins.OpCode) || ins.Operand is not MethodReference r || !q.NameMatches(r.Name)) continue;
            if (LoadedBuild.TryResolve(r) is not { } def || !q.Matches(def)) continue;
            rows.Add(new RefRow(b.KeyOf(b.OwnerOf(method)), b.KeyOf(def), ins.OpCode.Name, 1));
        }
        return Collapse(rows);
    }

    public static List<IRow> Callees(LoadedBuild b, MemberQuery q)
    {
        var rows = new List<RefRow>();
        foreach (var target in b.Methods.Where(m => !IlHasher.IsGenerated(m) && q.Matches(m)))
        foreach (var body in b.WithFolds(target).Where(m => m.HasBody))
        foreach (var ins in body.Body.Instructions)
        {
            if (IsCall(ins.OpCode) && ins.Operand is MethodReference r && !IlHasher.IsGenerated(r))
                rows.Add(new RefRow(b.KeyOf(target), b.KeyOf(r), ins.OpCode.Name, 1));
        }
        return Collapse(rows);
    }

    /// <summary><c>ldflda</c> counts as both a read and a write: the address can be stored through.</summary>
    public static List<IRow> FieldAccess(LoadedBuild b, MemberQuery q, bool writes)
    {
        var rows = new List<RefRow>();
        foreach (var (method, ins) in Instructions(b))
        {
            if (ins.Operand is not FieldReference f || !q.NameMatches(f.Name)) continue;
            var hit = ins.OpCode.Code switch
            {
                Code.Ldfld or Code.Ldsfld => !writes,
                Code.Stfld or Code.Stsfld => writes,
                Code.Ldflda or Code.Ldsflda => true,
                _ => false,
            };
            if (!hit || LoadedBuild.TryResolve(f) is not { } def || !q.Matches(def)) continue;
            rows.Add(new RefRow(b.KeyOf(b.OwnerOf(method)), IlHasher.Normalize(def.DeclaringType.FullName) + "::" + def.Name, ins.OpCode.Name, 1));
        }
        return Collapse(rows);
    }

    /// <summary>Transitive subclasses (and implementers, for an interface), by name: no cross-assembly resolution needed.</summary>
    public static List<IRow> Subclasses(LoadedBuild b, string type)
    {
        var children = new Dictionary<string, List<TypeDefinition>>();
        foreach (var t in b.Types)
        foreach (var parent in Parents(t))
        {
            if (!children.TryGetValue(parent, out var list)) children[parent] = list = new List<TypeDefinition>();
            list.Add(t);
        }

        var roots = children.Keys.Where(k => MemberQuery.NameMatches(k, type)).ToList();
        var rows = new List<IRow>();
        var seen = new HashSet<string>();
        void Walk(string parent, int depth)
        {
            if (!children.TryGetValue(parent, out var kids)) return;
            foreach (var kid in kids.OrderBy(k => k.FullName, StringComparer.Ordinal))
            {
                var name = Name(kid);
                if (!seen.Add(name)) continue;
                rows.Add(new TypeRow(name, parent, depth, kid.Module.Assembly.Name.Name));
                Walk(name, depth + 1);
            }
        }
        foreach (var root in roots) Walk(root, 1);
        return rows;
    }

    public static List<IRow> Strings(LoadedBuild b, Regex pattern)
    {
        var rows = new List<IRow>();
        var seen = new HashSet<(string, string)>();
        foreach (var (method, ins) in Instructions(b))
        {
            if (ins.OpCode.Code != Code.Ldstr || ins.Operand is not string s || !pattern.IsMatch(s)) continue;
            var owner = b.KeyOf(b.OwnerOf(method));
            if (seen.Add((owner, s))) rows.Add(new StringRow(owner, s));
        }
        return rows;
    }

    public static IEnumerable<(MethodDefinition Method, Instruction Ins)> Instructions(LoadedBuild b) =>
        b.Methods.Where(m => m.HasBody).SelectMany(m => m.Body.Instructions.Select(i => (m, i)));

    public static string Name(TypeReference t) => IlHasher.Normalize(t.GetElementType().FullName);

    private static IEnumerable<string> Parents(TypeDefinition t)
    {
        if (t.BaseType is { } bt) yield return Name(bt);
        foreach (var i in t.Interfaces) yield return Name(i.InterfaceType);
    }

    private static List<IRow> Collapse(List<RefRow> rows) =>
        rows.GroupBy(r => (r.From, r.To, r.Op))
            .Select(g => (IRow)(g.First() with { Count = g.Count() }))
            .OrderBy(r => ((RefRow)r).From, StringComparer.Ordinal).ThenBy(r => ((RefRow)r).To, StringComparer.Ordinal)
            .ToList();
}
