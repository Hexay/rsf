using System.Linq;
using System.Text.Json;
using Xunit;

public class Opaque
{
    public int A = 1, B = 2;
}

public class EncodingFixture
{
    public EntityRef Set = new EntityRef { uid = new NetworkableId(77) };
    public EntityRef Unset;
    public EntityRef<BaseEntity> Typed = new EntityRef<BaseEntity> { uid = new NetworkableId(78) };
    public EntityRef[] Refs = { new EntityRef { uid = new NetworkableId(5) }, default };
    public Opaque Unwritable = new Opaque();
    public Opaque NoObject;
    public string NoText;
    public int Throws => throw new System.InvalidOperationException();

    public Opaque ReturnsOpaque(int x) => Unwritable;
}

/// A `null` in a record means null: what the tap can't read or write leaves its key out.
public class ProbeEncodingTests : ArmedTap
{
    public ProbeEncodingTests() => Arm(1, @"
        [[probe]]
        fn = ""EncodingFixture.ReturnsOpaque""
        ret = true
        state = [""Set"", ""Unset"", ""Typed"", ""Refs"", ""Unwritable"", ""NoObject"", ""NoText"", ""Throws"", ""NoSuchMember"", ""Unwritable.A""]");

    [Fact]
    public void NullMeansNull()
    {
        new EncodingFixture().ReturnsOpaque(3);
        var r = Assert.Single(Records());
        Assert.Empty(Warnings);
        var v = r.GetProperty("pre").GetProperty("nodes")[0].GetProperty("v");
        Assert.Equal(new[] { "Set", "Unset", "Typed", "Refs", "NoObject", "NoText", "Unwritable.A" }, v.EnumerateObject().Select(p => p.Name));
        Assert.Equal(77, v.GetProperty("Set").GetInt32());
        Assert.Equal(0, v.GetProperty("Unset").GetInt32());
        Assert.Equal(78, v.GetProperty("Typed").GetInt32());
        Assert.Equal("[5,0]", v.GetProperty("Refs").GetRawText());
        Assert.Equal(JsonValueKind.Null, v.GetProperty("NoObject").ValueKind);
        Assert.Equal(JsonValueKind.Null, v.GetProperty("NoText").ValueKind);
        Assert.Equal(2, r.GetProperty("enc").GetInt32());
        Assert.Equal(3, r.GetProperty("v").GetProperty("x").GetInt32());
        Assert.False(r.GetProperty("v").TryGetProperty("ret", out _));
    }
}
