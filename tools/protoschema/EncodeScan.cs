using Mono.Cecil;
using Mono.Cecil.Cil;

namespace ProtoSchema;

/// <param name="Writer">ProtocolParser write method, or Serialize / SerializeDelta of a nested type</param>
/// <param name="Guard">always | nonDefault | changed | required — the condition in front of the tag write</param>
/// <param name="DeltaPrev">for a nested SerializeDelta: field (previous.F) or self (the element itself)</param>
internal sealed record EncodeBlock(
    string Field, List<int> TagBytes, string Writer, TypeReference? WriterType, int? Reserve, string Guard, string? DeltaPrev, bool InLoop,
    HashSet<string> GuardConsts)
{
    /// <summary>The key the tag bytes spell, as a varint.</summary>
    public (int No, int Wire) Key()
    {
        long key = 0;
        for (var i = 0; i < TagBytes.Count; i++) key |= (long)(TagBytes[i] & 0x7f) << (7 * i);
        return ((int)(key >> 3), (int)(key & 7));
    }
}

/// <summary>
/// Splits a generated Serialize / SerializeDelta body into one block per value write. Each write is
/// [guard on the field] [tag bytes via WriteByte] [GetRange(N)] [writer call] [length back-patch].
/// The field is the one the writer's arguments load, or — for a loop element held in a local — the
/// list the loop body indexes. The guard starts at the first load of that field after the previous write.
/// </summary>
internal static class EncodeScanner
{
    private const string Required = "Required by proto specification.";

    public static List<EncodeBlock> Scan(MethodDefinition m, string owner)
    {
        var ins = m.Body.Instructions;
        var writers = Enumerable.Range(0, ins.Count).Where(i => IsWriter(ins[i])).ToList();
        var blocks = new List<EncodeBlock>();
        var prev = -1;
        foreach (var w in writers)
        {
            blocks.Add(ReadBlock(m, ins, prev + 1, w, owner));
            prev = w;
        }
        var dup = blocks.GroupBy(b => b.Field).FirstOrDefault(g => g.Count() > 1);
        if (dup != null) throw new ShapeException($"{owner}.{m.Name}: field {dup.Key} is written twice");
        return blocks;
    }

    private static EncodeBlock ReadBlock(MethodDefinition m, IList<Instruction> ins, int from, int writerAt, string owner)
    {
        var where = $"{owner}.{m.Name} IL_{ins[writerAt].Offset:x4}";
        var tagEnd = writerAt - 1;
        while (tagEnd >= from && !IsTagWrite(ins, tagEnd)) tagEnd--;
        if (tagEnd < from) throw new ShapeException($"{where}: value write without a tag");
        var tagStart = tagEnd;
        while (tagStart - 3 >= from && IsTagWrite(ins, tagStart - 3)) tagStart -= 3;
        var tags = Enumerable.Range(0, (tagEnd - tagStart) / 3 + 1).Select(k => Il.LdcI4(ins[tagStart + 3 * k - 1])!.Value & 0xff).ToList();

        var field = Enumerable.Range(tagEnd + 1, writerAt - tagEnd - 1).Select(i => Il.OwnField(ins[i], owner)).FirstOrDefault(f => f != null)
            ?? Enumerable.Range(from, tagStart - from).Reverse().Select(i => Il.OwnField(ins[i], owner)).FirstOrDefault(f => f != null)
            ?? throw new ShapeException($"{where}: cannot tell which field is written");
        var guardStart = Enumerable.Range(from, tagStart - 2 - from).FirstOrDefault(i => Il.OwnField(ins[i], owner)?.Name == field.Name, -1);
        var guard = guardStart < 0 ? new List<Instruction>() : ins.Skip(guardStart).Take(tagStart - 2 - guardStart).ToList();

        int? reserve = null;
        for (var i = tagEnd + 1; i < writerAt; i++)
            if (Il.Calls(ins[i], Il.BufferStream, "GetRange") && Il.LdcI4(ins[i - 1]) is { } n) reserve = n;

        var writer = (MethodReference)ins[writerAt].Operand;
        var kind = guard.Any(i => i.OpCode.Code == Code.Ldstr && (string)i.Operand == Required) ? "required"
            : guard.Any(i => Il.ArgIndex(i, m) == 2) ? "changed"
            : guard.Any(Il.IsConditionalBranch) ? "nonDefault"
            : "always";
        var inLoop = guard.Any(i => Il.Callee(i) is { Name: "get_Item" } c && c.DeclaringType.Name == "List`1");
        var nested = writer.DeclaringType.FullName != Il.Parser;
        var consts = guardStart < 0 ? new HashSet<string>()
            : Enumerable.Range(guardStart, guard.Count).Select(i => DecodeScanner.Literal(ins, i)).OfType<string>().ToHashSet();
        return new EncodeBlock(field.Name, tags, writer.Name, nested ? writer.DeclaringType : null, reserve, kind,
            writer.Name == "SerializeDelta" ? DeltaPrev(m, ins, writerAt, where) : null, inLoop, consts);
    }

    /// <summary>`ldarg.0; ldc.i4 b; callvirt BufferStream::WriteByte` ending at <paramref name="call"/>.</summary>
    private static bool IsTagWrite(IList<Instruction> ins, int call) =>
        call >= 2 && Il.Calls(ins[call], Il.BufferStream, "WriteByte") && Il.LdcI4(ins[call - 1]) != null && ins[call - 2].OpCode.Code == Code.Ldarg_0;

    private static bool IsWriter(Instruction x) => Il.Callee(x) is { } c && (
        c.DeclaringType.FullName == Il.Parser && c.Name.StartsWith("Write", StringComparison.Ordinal)
            && c.Parameters.Count > 0 && c.Parameters[0].ParameterType.Name == Il.BufferStream
        || c.Name is "Serialize" or "SerializeDelta");

    private static string DeltaPrev(MethodDefinition m, IList<Instruction> ins, int call, string where)
    {
        var last = ins[call - 1];
        var isMember = last.OpCode.Code is Code.Ldfld || Il.Callee(last) is { Name: var n } && n.StartsWith("get_", StringComparison.Ordinal);
        if (isMember && Il.ArgIndex(ins[call - 2], m) == 2) return "field";
        if (last.OpCode.Code.ToString().StartsWith("Ldloc", StringComparison.Ordinal)
            && ins[call - 2].OpCode == last.OpCode && Equals(ins[call - 2].Operand, last.Operand)) return "self";
        throw new ShapeException($"{where}: SerializeDelta's previous is neither previous.F nor the element");
    }
}
