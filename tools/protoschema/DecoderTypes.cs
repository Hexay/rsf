using Mono.Cecil;

namespace ProtoSchema;

/// <summary>Maps (CLR field type, ProtocolParser reader) to a schema type. Unknown pairs fail loudly.</summary>
internal static class DecoderTypes
{
    public static bool IsList(TypeReference t) => t is GenericInstanceType g && g.ElementType.FullName == "System.Collections.Generic.List`1";

    public static (string Type, string? Ref, string? Wrapper) Map(TypeReference elem, DecodeArm arm, string where, Extractor x)
    {
        var clr = elem.FullName;
        switch (arm.Reader)
        {
            case "Message":
                var codec = arm.ReaderType!.FullName;
                if (codec == clr && x.IsMessage(clr)) return ("message", clr, null);
                if (x.HasCodec(clr, codec)) return ("message", clr, null);
                throw new ShapeException($"{where}: {clr} decoded by {codec}, which is neither its IProto nor its codec");
            case "ReadUInt64" when Resolve(elem) is { IsEnum: true } e:
                x.AddEnum(e);
                return ("enum", e.FullName, null);
            case "ReadUInt64" when Resolve(elem) is { IsValueType: true, IsPrimitive: false } w && WrapperField(w) is { } field:
                x.AddWrapper(w, field);
                return ("uint64", null, w.FullName);
        }
        var type = (arm.Reader, clr) switch
        {
            ("ReadUInt64", "System.Int32") => "int32",
            ("ReadUInt64", "System.Int64") => "int64",
            ("ReadUInt64", "System.UInt64") => "uint64",
            ("ReadUInt32", "System.UInt32") => "uint32",
            ("ReadZInt32", "System.Int32") => "sint32",
            ("ReadZInt64", "System.Int64") => "sint64",
            ("ReadFixedInt32", "System.Int32") => "sfixed32",
            ("ReadFixedInt64", "System.Int64") => "sfixed64",
            ("ReadSingle", "System.Single") => "float",
            ("ReadDouble", "System.Double") => "double",
            ("ReadBool", "System.Boolean") => "bool",
            ("ReadString", "System.String") => "string",
            ("ReadBytes", "System.Byte[]") => "bytes",
            ("ReadPooledBytes", "System.ArraySegment`1<System.Byte>") => "pooledBytes",
            _ => throw new ShapeException($"{where}: no mapping for {arm.Reader} into {clr}"),
        };
        return (type, null, null);
    }

    public static int WireOf(string type) => type switch
    {
        "int32" or "int64" or "uint32" or "uint64" or "sint32" or "sint64" or "bool" or "enum" => 0,
        "double" or "sfixed64" => 1,
        "string" or "bytes" or "pooledBytes" or "message" => 2,
        "float" or "sfixed32" => 5,
        _ => throw new ShapeException("no wire type for " + type),
    };

    /// <summary>Schema name of an enum's underlying CLR type.</summary>
    public static string ScalarOf(string clr, string where) => clr switch
    {
        "System.Int32" => "int32",
        "System.UInt32" => "uint32",
        "System.Int64" => "int64",
        "System.UInt64" => "uint64",
        "System.Int16" => "int16",
        "System.UInt16" => "uint16",
        "System.Byte" => "uint8",
        "System.SByte" => "int8",
        _ => throw new ShapeException($"{where}: unsupported enum underlying type {clr}"),
    };

    private static TypeDefinition? Resolve(TypeReference t)
    {
        try { return t.Resolve(); }
        catch (AssemblyResolutionException) { return null; }
    }

    /// <summary>The single uint64 instance field of an id wrapper struct, e.g. NetworkableId.Value.</summary>
    private static string? WrapperField(TypeDefinition w)
    {
        var inst = w.Fields.Where(f => !f.IsStatic).ToList();
        return inst.Count == 1 && inst[0].FieldType.FullName == "System.UInt64" ? inst[0].Name : null;
    }
}
