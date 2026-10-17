using Mono.Cecil;
using Mono.Cecil.Cil;

namespace ProtoSchema;

/// <summary>One `case` arm of a generated Deserialize: everything between two ValidateFieldOrder calls.</summary>
/// <param name="Reader">ProtocolParser method name, or "Message" for a nested DeserializeLengthDelimited</param>
/// <param name="ReaderType">declaring type of the nested DeserializeLengthDelimited</param>
internal sealed record DecodeArm(
    int? FieldNo, bool Repeated, string? Reader, TypeReference? ReaderType, Member? Target,
    int? WireCheck, bool ConsumesRepeated, bool Skips);

internal sealed record DecodeScan(List<DecodeArm> Arms, SortedDictionary<string, string> Resets);

/// <summary>
/// Reads `Deserialize(BufferStream, T, bool)`. Shape (report 09 §3): a first-byte switch for keys &lt; 16
/// with a skip arm per known field behind it, then a key.Field switch whose arms for fields ≥ 16 read
/// only when the wire type matches, then one default skip arm.
/// </summary>
internal static class DecodeScanner
{
    public static DecodeScan Scan(MethodDefinition m, string owner)
    {
        var ins = m.Body.Instructions;
        var calls = Enumerable.Range(0, ins.Count).Where(i => Il.Calls(ins[i], Il.BufferStream, "ValidateFieldOrder")).ToList();
        if (calls.Count == 0) throw new ShapeException($"{owner}: Deserialize has no ValidateFieldOrder");

        var arms = new List<DecodeArm>();
        for (var k = 0; k < calls.Count; k++)
        {
            var at = calls[k];
            var end = k + 1 < calls.Count ? calls[k + 1] : ins.Count;
            arms.Add(ReadArm(ins, at, end, owner));
        }

        return new DecodeScan(arms, Resets(ins, owner));
    }

    /// <summary>
    /// Members a non-delta decode resets before reading (`if (!isDelta) { x = 0; y = 1f; … }`), with the
    /// value as a literal: a number, null, or "zero" for an initobj'd struct. Lists are only allocated.
    /// </summary>
    private static SortedDictionary<string, string> Resets(IList<Instruction> ins, string owner)
    {
        var firstRead = Enumerable.Range(0, ins.Count).First(i => Il.Calls(ins[i], Il.BufferStream, "ReadByte"));
        var resets = new SortedDictionary<string, string>(StringComparer.Ordinal);
        for (var i = 1; i < firstRead; i++)
        {
            if (Il.OwnField(ins[i], owner) is not { } f || DecoderTypes.IsList(f.FieldType)) continue;
            if (!f.IsStore && ins[i + 1].OpCode.Code == Code.Initobj) resets[f.Name] = "zero";
            else if (f.IsStore) resets[f.Name] = Literal(ins, i - 1) ?? throw new ShapeException($"{owner}: decode preamble stores a non-constant into {f.Name}");
        }
        return resets;
    }

    public static string? Literal(IList<Instruction> ins, int i)
    {
        var inv = System.Globalization.CultureInfo.InvariantCulture;
        return ins[i].OpCode.Code switch
        {
            Code.Ldnull => "null",
            Code.Ldc_I8 => ((long)ins[i].Operand).ToString(inv),
            Code.Ldc_R4 => ((float)ins[i].Operand).ToString("R", inv),
            Code.Ldc_R8 => ((double)ins[i].Operand).ToString("R", inv),
            Code.Conv_I8 or Code.Conv_U8 => Il.LdcI4(ins[i - 1])?.ToString(inv),
            _ => Il.LdcI4(ins[i])?.ToString(inv),
        };
    }

    private static DecodeArm ReadArm(IList<Instruction> ins, int at, int end, string owner)
    {
        int? fieldNo = Il.LdcI4(ins[at - 3]);
        if (fieldNo == null && !Il.Calls(ins[at - 3], Il.Key, "get_Field"))
            throw new ShapeException($"{owner}: ValidateFieldOrder at IL_{ins[at].Offset:x4} has no constant or key.Field id");
        var repeated = Il.LdcI4(ins[at - 2]) is { } r ? r != 0 : throw new ShapeException($"{owner}: non-constant fieldIsRepeated");

        string? reader = null;
        TypeReference? readerType = null;
        Member? target = null;
        int? wire = null;
        bool consumes = false, skips = false;
        for (var i = at + 1; i < end; i++)
        {
            var x = ins[i];
            if (Il.Calls(x, Il.Parser, "SkipKey")) skips = true;
            else if (Il.Calls(x, Il.BufferStream, "ConsumeRepeatedElement")) consumes = true;
            // `== Wire.Varint` compiles to a bare brtrue past the read.
            else if (Il.Calls(x, Il.Key, "get_WireType"))
                wire = Il.LdcI4(ins[i + 1]) ?? (ins[i + 1].OpCode.Code is Code.Brtrue or Code.Brtrue_S ? 0
                    : throw new ShapeException($"{owner}: unrecognised wire check at IL_{x.Offset:x4}"));
            else if (Il.Callee(x) is { } c && c.DeclaringType.FullName == Il.Parser && c.Name.StartsWith("Read", StringComparison.Ordinal) && c.Name != "ReadKey")
                reader = Same(reader, c.Name, owner, x);
            else if (Il.Callee(x) is { Name: "DeserializeLengthDelimited" } d)
            {
                reader = Same(reader, "Message", owner, x);
                readerType = d.DeclaringType;
            }
            else if (Il.OwnField(x, owner) is { } f)
            {
                if (target != null && target.Name != f.Name)
                    throw new ShapeException($"{owner}: arm for field {fieldNo} touches both {target.Name} and {f.Name}");
                target = f;
            }
        }
        if (reader == null && !skips) throw new ShapeException($"{owner}: arm for field {fieldNo} neither reads nor skips");
        return new DecodeArm(fieldNo, repeated, reader, readerType, target, wire, consumes, skips && reader == null);
    }

    private static string Same(string? prev, string now, string owner, Instruction at) =>
        prev == null || prev == now ? now : throw new ShapeException($"{owner}: arm mixes readers {prev} and {now} at IL_{at.Offset:x4}");
}
