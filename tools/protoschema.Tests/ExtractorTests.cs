using ProtoSchema;
using Xunit;

namespace ProtoSchema.Tests;

/// <summary>Extracts the real Rust.Data.dll once. RSF_RUST_DATA overrides the default staging build.</summary>
public sealed class SchemaFixture
{
    private const string DefaultDll = @"C:\rust-builds\staging-26139947\RustDedicated_Data\Managed\Rust.Data.dll";

    internal SchemaDoc Schema { get; }

    public SchemaFixture()
    {
        var dll = Environment.GetEnvironmentVariable("RSF_RUST_DATA") ?? DefaultDll;
        if (!File.Exists(dll)) throw new FileNotFoundException("extractor tests need a Rust.Data.dll; set RSF_RUST_DATA", dll);
        Schema = Extractor.Run(dll, "test");
    }

    internal MessageDef Message(string name) => Schema.Messages.Single(m => m.Name == name);
    internal FieldDef Field(string message, string field) => Message(message).Fields.Single(f => f.Name == field);
}

public class ExtractorTests(SchemaFixture fx) : IClassFixture<SchemaFixture>
{
    [Fact]
    public void Inventory_covers_every_IProto_type_and_the_external_codecs()
    {
        Assert.Equal(493, fx.Schema.Messages.Count(m => m.Kind != "external"));
        Assert.Equal(
            ["Facepunch.Nexus.Uuid", "UnityEngine.Color", "UnityEngine.Ray", "UnityEngine.Vector2", "UnityEngine.Vector3", "UnityEngine.Vector4"],
            fx.Schema.Messages.Where(m => m.Kind == "external").Select(m => m.Name));
        Assert.Equal(["ItemContainerId", "ItemId", "NetworkableId"], fx.Schema.Wrappers.Select(w => w.Name));
    }

    [Fact]
    public void PlayerTick_required_messages_carry_their_reserved_prefix_widths()
    {
        var input = fx.Field("PlayerTick", "inputState");
        Assert.True(input.Required);
        Assert.Equal((1, "InputMessage", 1, "always"), (input.No, input.Ref, input.Reserve, input.Delta));
        var model = fx.Field("PlayerTick", "modelState");
        Assert.Equal((4, 2, "field"), (model.No, model.Reserve, model.DeltaPrev));
    }

    [Fact]
    public void Id_wrappers_are_plain_varints_always_written_in_deltas()
    {
        var f = fx.Field("PlayerTick", "activeItem");
        Assert.Equal(("uint64", "ItemId", 0, "nonDefault", "always"), (f.Type, f.Wrapper, f.Wire, f.Ser, f.Delta));
    }

    [Fact]
    public void Vector3_is_an_external_message_of_fixed32_floats_that_resets_on_full_decode()
    {
        var v = fx.Message("UnityEngine.Vector3");
        Assert.Equal("UnityEngine.Vector3Serialized", v.Codec);
        Assert.All(v.Fields, f => Assert.Equal(("float", 5, "0"), (f.Type, f.Wire, f.Default)));
        var pos = fx.Field("PlayerTick", "position");
        Assert.Equal(("message", "UnityEngine.Vector3", "changed", 1), (pos.Type, pos.Ref, pos.Delta, pos.Reserve));
    }

    [Fact]
    public void Fields_from_16_up_come_from_the_key_switch_with_the_right_wire()
    {
        var skin = fx.Field("ProtoBuf.Item", "skinid");
        Assert.Equal((16, "uint64", 0), (skin.No, skin.Type, skin.Wire));
        var contents = fx.Field("ProtoBuf.Item", "contents");
        Assert.Equal((100, "ProtoBuf.ItemContainer", 5), (contents.No, contents.Ref, contents.Reserve));
    }

    [Fact]
    public void Repeated_messages_are_delta_encoded_against_themselves()
    {
        var f = fx.Field("ProtoBuf.Item", "ownership");
        Assert.Equal((20, true, "each", 5, "self"), (f.No, f.Repeated, f.Ser, f.Reserve, f.DeltaPrev));
    }

    [Fact]
    public void Bools_and_rays_are_unconditional_in_deltas()
    {
        Assert.Equal(("bool", "nonDefault", "always"), Shape(fx.Field("ProtoBuf.CreateBuilding", "onterrain")));
        Assert.Equal(("message", "nonDefault", "always"), Shape(fx.Field("ProtoBuf.CreateBuilding", "ray")));
    }

    [Fact]
    public void Non_zero_proto2_defaults_are_recovered_from_the_decode_preamble()
    {
        Assert.Equal("1", fx.Field("ProtoBuf.AppCameraRays", "timeOfDay").Default);
        var state = fx.Field("ProtoBuf.RespawnInformation/SpawnOptions", "respawnState");
        Assert.Equal(("enum", "1", "always"), (state.Type, state.Default, state.Ser));
    }

    [Fact]
    public void Enums_are_collected_with_their_values()
    {
        var e = fx.Schema.Enums.Single(x => x.Name == "ProtoBuf.WorldMessage/MessageType");
        Assert.Equal("int32", e.Underlying);
        Assert.NotEmpty(e.Values);
    }

    [Fact]
    public void Json_is_deterministic_and_sorted()
    {
        Assert.Equal(fx.Schema.ToJson(), fx.Schema.Sorted().ToJson());
        var names = fx.Schema.Messages.Select(m => m.Name).ToList();
        Assert.Equal(names.Order(StringComparer.Ordinal), names);
        Assert.All(fx.Schema.Messages, m => Assert.Equal(m.Fields.Select(f => f.No).Order(), m.Fields.Select(f => f.No)));
    }

    private static (string, string, string) Shape(FieldDef f) => (f.Type, f.Ser, f.Delta);
}
