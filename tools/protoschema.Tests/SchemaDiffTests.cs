using ProtoSchema;
using Xunit;

namespace ProtoSchema.Tests;

public class SchemaDiffTests
{
    private static FieldDef F(int no, string name, string type = "int32") =>
        new(no, name, type, null, null, 0, false, false, "nonDefault", "changed", null, null, null);

    private static SchemaDoc Doc(params MessageDef[] messages) => new("b", "Rust.Data.dll", "", messages.ToList(), [], []);

    [Fact]
    public void Reports_added_removed_and_retyped_fields()
    {
        var a = Doc(new MessageDef("M", "class", null, [F(1, "a"), F(2, "b")]), new MessageDef("Gone", "class", null, []));
        var b = Doc(new MessageDef("M", "class", null, [F(1, "a", "uint32"), F(3, "c")]), new MessageDef("New", "class", null, [F(1, "x")]));
        Assert.Equal(
            [
                "- message Gone",
                "+ message New (1 fields)",
                "~ M: 1 a: int32 ser=nonDefault delta=changed -> 1 a: uint32 ser=nonDefault delta=changed",
                "~ M: - 2 b: int32 ser=nonDefault delta=changed",
                "~ M: + 3 c: int32 ser=nonDefault delta=changed",
            ],
            SchemaDiff.Compute(a, b));
    }

    [Fact]
    public void Identical_schemas_have_no_changes() =>
        Assert.Empty(SchemaDiff.Compute(Doc(new MessageDef("M", "class", null, [F(1, "a")])), Doc(new MessageDef("M", "class", null, [F(1, "a")]))));

    [Fact]
    public void Multi_byte_tags_decode_as_varint_keys() =>
        Assert.Equal((20, 2), new EncodeBlock("f", [162, 1], "Serialize", null, 5, "always", null, false, []).Key());
}
