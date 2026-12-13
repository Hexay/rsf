using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>What a method's IL can return: <c>constant</c> (that is the whole body), <c>one</c> value, or <c>many</c>.</summary>
internal sealed record ReturnValuesRow(string Key, string Type, string Values) : IRow
{
    public string Text() => $"{Key}\t{Type}\t{Values}";
}

internal static class ReturnValues
{
    /// <summary><c>xref return-values</c>: every method returning a value, by index key; type bool, enum or other.</summary>
    public static List<IRow> All(LoadedBuild b) =>
        b.Methods.Where(m => m.HasBody && m.ReturnType.MetadataType != MetadataType.Void)
            .Select(m => (IRow)new ReturnValuesRow(b.KeyOf(m), Kind(m.ReturnType), IsConstant(m) ? "constant" : One(m) ? "one" : "many"))
            .OrderBy(r => ((ReturnValuesRow)r).Key, StringComparer.Ordinal)
            .ToList();

    private static string Kind(TypeReference t)
    {
        if (t.MetadataType == MetadataType.Boolean) return "bool";
        if (t.IsGenericParameter || t.IsArray || t.IsByReference || !t.IsValueType) return "other";
        try { return t.Resolve()?.IsEnum == true ? "enum" : "other"; }
        catch (AssemblyResolutionException) { return "other"; }
    }

    /// <summary>The body is <c>ld&lt;constant&gt;; ret</c> and nothing else: no call, write, throw or branch.</summary>
    internal static bool IsConstant(MethodDefinition m)
    {
        var il = m.Body.Instructions.Where(i => i.OpCode.Code != Code.Nop).ToList();
        return !m.Body.HasExceptionHandlers && il.Count == 2 && il[1].OpCode.Code == Code.Ret
            && (Constant(il[0]) != null || il[0].OpCode.Code is Code.Ldnull or Code.Ldstr or Code.Ldc_R4 or Code.Ldc_R8);
    }

    /// <summary>Every <c>ret</c> returns the same constant. Anything but a constant, directly or through one
    /// local whose every store is a constant, counts as able to differ.</summary>
    internal static bool One(MethodDefinition m)
    {
        var il = m.Body.Instructions;
        var values = new HashSet<long>();
        foreach (var ret in il.Where(i => i.OpCode.Code == Code.Ret))
            if (!Constants(m, ret, values)) return false;
        return values.Count <= 1;
    }

    private static bool Constants(MethodDefinition m, Instruction at, HashSet<long> into)
    {
        foreach (var prev in Reaching(m, at))
        {
            if (Constant(prev) is { } c) into.Add(c);
            else if (Local(prev, Load) is { } l)
            {
                if (l >= m.Body.Variables.Count) return false;
                // an address taken can store anything; InitLocals' zero counts when the local is read
                if (m.Body.Instructions.Any(i => i.OpCode.Code is Code.Ldloca or Code.Ldloca_S && ((VariableDefinition)i.Operand).Index == l)) return false;
                var stores = m.Body.Instructions.Where(i => Local(i, Store) == l).ToList();
                if (stores.Count == 0) into.Add(0);
                foreach (var s in stores)
                foreach (var v in Reaching(m, s))
                    if (Constant(v) is { } k) into.Add(k);
                    else return false;
            }
            else return false;
        }
        return true;
    }

    /// <summary>The instructions control comes from at <paramref name="at"/>, unconditional branches skipped.</summary>
    private static IEnumerable<Instruction> Reaching(MethodDefinition m, Instruction at)
    {
        var todo = new Stack<Instruction>([at]);
        var seen = new HashSet<Instruction>();
        while (todo.Count > 0)
        {
            var i = todo.Pop();
            if (!seen.Add(i)) continue;
            foreach (var j in m.Body.Instructions.Where(j => Targets(j, i)))
                if (j.OpCode.Code is Code.Br or Code.Br_S) todo.Push(j);
                else yield return j;
            if (i.Previous is { } p && p.OpCode.FlowControl is not (FlowControl.Branch or FlowControl.Return or FlowControl.Throw))
                if (p.OpCode.Code == Code.Nop) todo.Push(p);
                else yield return p;
        }
    }

    private static bool Targets(Instruction from, Instruction to) =>
        from.Operand == to || from.Operand is Instruction[] many && many.Contains(to);

    private static long? Constant(Instruction i) => i.OpCode.Code switch
    {
        Code.Ldc_I4_M1 => -1,
        >= Code.Ldc_I4_0 and <= Code.Ldc_I4_8 => i.OpCode.Code - Code.Ldc_I4_0,
        Code.Ldc_I4_S => (sbyte)i.Operand,
        Code.Ldc_I4 => (int)i.Operand,
        Code.Ldc_I8 => (long)i.Operand,
        _ => null,
    };

    private static readonly Code[] Load = [Code.Ldloc_0, Code.Ldloc_1, Code.Ldloc_2, Code.Ldloc_3];
    private static readonly Code[] Store = [Code.Stloc_0, Code.Stloc_1, Code.Stloc_2, Code.Stloc_3];

    /// <summary>The local index <paramref name="i"/> loads (or stores), by its short forms or its operand.</summary>
    private static int? Local(Instruction i, Code[] forms)
    {
        var at = Array.IndexOf(forms, i.OpCode.Code);
        if (at >= 0) return at;
        var load = forms == Load;
        var match = load ? i.OpCode.Code is Code.Ldloc or Code.Ldloc_S : i.OpCode.Code is Code.Stloc or Code.Stloc_S;
        return match ? ((VariableDefinition)i.Operand).Index : null;
    }
}
