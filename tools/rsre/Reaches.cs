using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>A method from which a read of a field can be reached: <c>Calls</c> = steps to the read (0 = reads it),
/// <c>Virtual</c> = steps that need an override of the method called (the fewest any path has).</summary>
internal sealed record ReachRow(string Key, int Calls, int Virtual) : IRow
{
    public string Text() => $"{Key}\t{Calls}\t{Virtual}";
}

/// <summary><see cref="ReachRow"/> for one of several member names.</summary>
internal sealed record NamedReachRow(string Name, ReachRow Row) : IRow
{
    public string Text() => $"{Name}\t{Row.Text()}";
}

/// <summary>Who can reach a read: calls and delegates made, followed backwards.</summary>
internal sealed class Reaches
{
    private readonly LoadedBuild _build;
    private readonly Dictionary<MethodDefinition, HashSet<MethodDefinition>> _callers = new();
    private readonly List<(MethodDefinition From, FieldReference Field)> _reads = [];
    private readonly List<(MethodDefinition From, string Getter)> _gets = [];

    private Reaches(LoadedBuild b)
    {
        _build = b;
        foreach (var m in b.Methods.Where(m => m.HasBody))
        {
            var from = b.OwnerOf(m);
            foreach (var i in m.Body.Instructions)
                if (i.OpCode.Code is Code.Ldfld or Code.Ldflda or Code.Ldsfld or Code.Ldsflda) _reads.Add((from, (FieldReference)i.Operand));
                else if (i.Operand is MethodReference c)
                {
                    if (c.Name.StartsWith("get_")) _gets.Add((from, c.Name[4..]));
                    if (LoadedBuild.TryResolve(c) is not { } to) continue;
                    if (!_callers.TryGetValue(to, out var by)) _callers[to] = by = [];
                    by.Add(from);
                }
        }
    }

    /// <summary><c>xref reaches &lt;Type::field&gt;</c>. A generic type's static is named by the instance read
    /// (<c>PointEntity`1&lt;PowergridManager&gt;::ServerInstance</c>).</summary>
    public static List<IRow> Of(LoadedBuild b, string field)
    {
        var r = new Reaches(b);
        return r.From(r._reads.Where(x => Is(x.Field, field)).Select(x => x.From)).Cast<IRow>().ToList();
    }

    /// <summary><c>xref reaches-names &lt;file&gt;</c>: a member name per line; any type's field, auto-property or getter of that
    /// name counts. Rows only for a read by calls that name the method run, or one override the method itself calls.</summary>
    public static List<IRow> Names(LoadedBuild b, IEnumerable<string> names)
    {
        var r = new Reaches(b);
        var by = r._reads.Select(x => (Name: Plain(x.Field.Name), x.From)).Concat(r._gets.Select(x => (Name: x.Getter, x.From))).ToLookup(x => x.Name, x => x.From);
        return names.Where(n => n.Length > 0).Distinct()
            .SelectMany(n => r.From(by[n]).Where(x => x.Virtual == 0 || x.Calls == 1).Select(x => (IRow)new NamedReachRow(n, x))).ToList();
    }

    private List<ReachRow> From(IEnumerable<MethodDefinition> readers)
    {
        var found = new Dictionary<MethodDefinition, ReachRow>();
        var queue = new PriorityQueue<(MethodDefinition Method, int Calls, int Virtual), (int, int)>();
        void Reach(MethodDefinition m, int calls, int over) => queue.Enqueue((m, calls, over), (over, calls));
        foreach (var m in readers.Distinct()) Reach(m, 0, 0);
        while (queue.TryDequeue(out var at, out _))
        {
            if (!found.TryAdd(at.Method, new(_build.KeyOf(at.Method), at.Calls, at.Virtual))) continue;
            foreach (var c in _callers.GetValueOrDefault(at.Method) ?? []) Reach(c, at.Calls + 1, at.Virtual);
            foreach (var slot in Overridden(at.Method))
            foreach (var c in _callers.GetValueOrDefault(slot) ?? []) Reach(c, at.Calls + 1, at.Virtual + 1);
        }
        return found.Values.OrderBy(r => r.Key, StringComparer.Ordinal).ToList();
    }

    /// <summary><c>&lt;X&gt;k__BackingField</c> → <c>X</c>.</summary>
    private static string Plain(string field) => field.StartsWith('<') && field.EndsWith(">k__BackingField") ? field[1..field.IndexOf('>')] : field;

    private static bool Is(FieldReference f, string field) =>
        field == $"{f.DeclaringType.FullName}::{f.Name}" || field == $"{Xref.Name(LoadedBuild.TryResolve(f)?.DeclaringType ?? f.DeclaringType)}::{f.Name}";

    /// <summary>The base and interface methods a call of which can run <paramref name="m"/>.</summary>
    internal static IEnumerable<MethodDefinition> Overridden(MethodDefinition m)
    {
        if (!m.IsVirtual) yield break;
        for (var t = m.DeclaringType; t is not null; t = Def(t.BaseType))
        {
            if (t != m.DeclaringType)
                foreach (var x in t.Methods.Where(x => x.IsVirtual && Same(x, m))) yield return x;
            foreach (var i in t.Interfaces.Select(i => Def(i.InterfaceType)).OfType<TypeDefinition>())
                foreach (var x in i.Methods.Where(x => Same(x, m))) yield return x;
        }
    }

    /// <summary>An explicit interface implementation's name ends with the interface method's.</summary>
    private static bool Same(MethodDefinition a, MethodDefinition b) =>
        (a.Name == b.Name || b.Name.EndsWith("." + a.Name)) && a.Parameters.Count == b.Parameters.Count
        && a.Parameters.Zip(b.Parameters).All(p => p.First.ParameterType.FullName == p.Second.ParameterType.FullName || p.First.ParameterType is GenericParameter);

    internal static TypeDefinition? Def(TypeReference? t)
    {
        try { return t?.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }
}
