using System.Text.Json;
using System.Text.Json.Serialization;

namespace ProtoSchema;

/// <summary>The canonical per-build IR. Field meanings: README.md "schema.json".</summary>
internal sealed record SchemaDoc(string Build, string Assembly, string Sha256, List<MessageDef> Messages, List<EnumDef> Enums, List<WrapperDef> Wrappers)
{
    private static readonly JsonSerializerOptions Options = new()
    {
        WriteIndented = true,
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    public SchemaDoc Sorted() => this with
    {
        Messages = Messages.OrderBy(m => m.Name, StringComparer.Ordinal)
            .Select(m => m with { Fields = m.Fields.OrderBy(f => f.No).ToList() }).ToList(),
        Enums = Enums.OrderBy(e => e.Name, StringComparer.Ordinal)
            .Select(e => e with { Values = e.Values.OrderBy(v => v.Value).ThenBy(v => v.Name, StringComparer.Ordinal).ToList() }).ToList(),
        Wrappers = Wrappers.OrderBy(w => w.Name, StringComparer.Ordinal).ToList(),
    };

    public string ToJson() => JsonSerializer.Serialize(Sorted(), Options).ReplaceLineEndings("\n") + "\n";

    public static SchemaDoc Load(string path) =>
        JsonSerializer.Deserialize<SchemaDoc>(File.ReadAllText(path), Options) ?? throw new InvalidDataException("empty schema " + path);
}

/// <param name="Kind">class | struct (IProto value type) | external (a foreign value type with an XSerialized codec)</param>
/// <param name="Codec">for external: the static codec class</param>
internal sealed record MessageDef(string Name, string Kind, string? Codec, List<FieldDef> Fields);

/// <param name="Type">scalar name, or enum / message (see Ref)</param>
/// <param name="Ser">always | nonDefault | each — when Serialize writes it</param>
/// <param name="Delta">always | changed | nonDefault | each — when SerializeDelta writes it</param>
/// <param name="Reserve">bytes reserved for the length prefix of a nested message (padded on write)</param>
/// <param name="DeltaPrev">field | self — what a nested SerializeDelta is diffed against</param>
/// <param name="Default">set when a non-delta decode resets the field first: the literal it resets to
/// (number, null, or zero for a struct); Serialize's nonDefault guard compares against it</param>
/// <param name="Emit">write position in Serialize/SerializeDelta; set on every field of a message whose
/// writers do not go in field-number order (e.g. ItemOwnershipAmount writes 3, 1, 2), else null</param>
internal sealed record FieldDef(
    int No, string Name, string Type, string? Ref, string? Wrapper, int Wire, bool Repeated, bool Required,
    string Ser, string Delta, int? Reserve, string? DeltaPrev, string? Default, int? Emit = null);

internal sealed record EnumDef(string Name, string Underlying, List<EnumValue> Values);

internal sealed record EnumValue(string Name, long Value);

/// <summary>A struct wrapping one uint64 (NetworkableId, ItemId …), written as a plain varint.</summary>
internal sealed record WrapperDef(string Name, string Field);
