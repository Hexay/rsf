using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre;

/// <summary>
/// Build-independent hash of a method's behaviour. Equal hashes across builds mean the method's IL
/// is unchanged modulo metadata tokens, offsets and compiler-generated ordinals. Rules: README.md § Hashing.
/// </summary>
internal static partial class IlHasher
{
    // Compiler-generated identifiers: <>c__DisplayClass12_0, <Spawn>b__3_0, <>9__12_0, <Run>d__5, <M>g__Local|5_0.
    [GeneratedRegex(@"<[\w.]*>[\w|]*__[\w|]*")]
    private static partial Regex GeneratedName();

    [GeneratedRegex(@"\d+")]
    private static partial Regex Digits();

    public static string Normalize(string name) =>
        GeneratedName().Replace(name, m => Digits().Replace(m.Value, "#"));

    public static bool IsGenerated(MemberReference member) =>
        member.Name.Contains('<') || (member.DeclaringType is { } t && IsGenerated(t));

    public static string Hash(MethodDefinition method) =>
        Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(Canonical(method))), 0, 16).ToLowerInvariant();

    /// <summary>The text the hash is taken over; diff two of these to see why hashes differ.</summary>
    public static string Canonical(MethodDefinition method)
    {
        var sb = new StringBuilder();
        Append(method, sb, new HashSet<MethodDefinition>());
        return sb.ToString();
    }

    private static void Append(MethodDefinition method, StringBuilder sb, HashSet<MethodDefinition> visited)
    {
        if (!visited.Add(method)) return;
        sb.Append("ret ").Append(Normalize(method.ReturnType.FullName)).Append('\n');
        if (!method.HasBody)
        {
            sb.Append("nobody ").Append(method.Attributes).Append('\n');
            return;
        }

        var body = method.Body;
        foreach (var local in body.Variables) sb.Append("local ").Append(Normalize(local.VariableType.FullName)).Append('\n');

        var index = new Dictionary<Instruction, int>();
        for (var i = 0; i < body.Instructions.Count; i++) index[body.Instructions[i]] = i;

        foreach (var ins in body.Instructions)
            sb.Append(ins.OpCode.Name).Append(' ').Append(Operand(ins.Operand, index)).Append('\n');

        foreach (var h in body.ExceptionHandlers)
        {
            sb.Append("eh ").Append(h.HandlerType).Append(' ')
              .Append(At(h.TryStart, index)).Append(' ').Append(At(h.TryEnd, index)).Append(' ')
              .Append(At(h.HandlerStart, index)).Append(' ').Append(At(h.HandlerEnd, index)).Append(' ')
              .Append(At(h.FilterStart, index)).Append(' ')
              .Append(h.CatchType is null ? "-" : Normalize(h.CatchType.FullName)).Append('\n');
        }

        foreach (var fold in FoldedInto(method))
        {
            sb.Append("fold {\n");
            Append(fold, sb, visited);
            sb.Append("}\n");
        }
    }

    /// <summary>Generated methods whose bodies count as this one's (one level): referenced lambdas, then the state machine.</summary>
    internal static IEnumerable<MethodDefinition> FoldedInto(MethodDefinition method)
    {
        if (!method.HasBody) yield break;
        foreach (var ins in method.Body.Instructions)
            if (ins.Operand is MethodReference callee && Foldable(callee) is { } def) yield return def;
        if (StateMachineMoveNext(method) is { } moveNext) yield return moveNext;
    }

    /// <summary>Lambdas and local functions live in generated methods; their bodies count as the caller's.</summary>
    private static MethodDefinition? Foldable(MethodReference callee)
    {
        if (!IsGenerated(callee)) return null;
        try { return callee.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    /// <summary>async/iterator methods are stubs; the code is in the state machine's MoveNext.</summary>
    private static MethodDefinition? StateMachineMoveNext(MethodDefinition method)
    {
        foreach (var attr in method.CustomAttributes)
        {
            var name = attr.AttributeType.Name;
            if (name is not ("AsyncStateMachineAttribute" or "IteratorStateMachineAttribute" or "AsyncIteratorStateMachineAttribute")) continue;
            if (attr.ConstructorArguments.Count == 1 && attr.ConstructorArguments[0].Value is TypeReference smRef)
                return smRef.Resolve()?.Methods.FirstOrDefault(m => m.Name == "MoveNext");
        }
        return null;
    }

    private static string Operand(object? operand, Dictionary<Instruction, int> index) => operand switch
    {
        null => "",
        Instruction target => "@" + At(target, index),
        Instruction[] targets => string.Join(",", targets.Select(t => "@" + At(t, index))),
        MemberReference member => Normalize(member.FullName),
        VariableDefinition v => "v" + v.Index,
        ParameterDefinition p => "a" + p.Sequence,
        string s => "\"" + s + "\"",
        float f => BitConverter.SingleToInt32Bits(f).ToString("x"),
        double d => BitConverter.DoubleToInt64Bits(d).ToString("x"),
        CallSite site => Normalize(site.FullName),
        _ => Convert.ToString(operand, System.Globalization.CultureInfo.InvariantCulture) ?? "",
    };

    private static string At(Instruction? ins, Dictionary<Instruction, int> index) =>
        ins is null ? "-" : index.TryGetValue(ins, out var i) ? i.ToString() : "end";
}
