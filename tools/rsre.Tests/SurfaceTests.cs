using Mono.Cecil;
using Rsre.Surface;
using Xunit;

namespace Rsre.Tests;

public class SurfaceTests
{
    private static readonly LoadedBuild Build = LoadedBuild.FromModules([ModuleDefinition.ReadModule(typeof(SurfaceTests).Assembly.Location)]);

    private static string Walk(string method)
    {
        var m = Build.Types.First(t => t.FullName == "SurfaceFixture").Methods.First(x => x.Name == method);
        var ops = SurfaceRpcs.Ordered(new NetReads(Build, 3, followVirtual: true).Walk(m));
        return string.Join(" ", ops.Select(o => o.Read + (o.Dynamic ? "*" : "") + (o.Guarded ? "!" : "")));
    }

    [Theory]
    [InlineData("Straight", "Int32 Float")]
    [InlineData("GuardExit", "Int32! UInt32!")]
    [InlineData("OptionalTrailing", "Int32 UInt64*!")]
    [InlineData("Loop", "UInt16 EntityID*!")]
    [InlineData("ViaHelper", "Int32 Float")]
    public void Reads_are_ordered_and_marked_dynamic_when_layout_varies_guarded_when_a_return_precedes(string method, string expected) =>
        Assert.Equal(expected, Walk(method));

    [Fact]
    public void A_stored_read_is_named_after_its_field()
    {
        var m = Build.Types.First(t => t.FullName == "SurfaceFixture").Methods.First(x => x.Name == "GuardExit");
        Assert.Equal("Stored", new NetReads(Build, 3, followVirtual: true).Walk(m)[0].Name);
    }

    private static Arg A(string read, bool dynamic = false) => new(read, "?", dynamic ? true : null, null, null, null);

    [Fact]
    public void Payload_match_reports_exact_short_and_trailing()
    {
        var args = new[] { A("Int32"), A("String"), A("UInt64", dynamic: true) };
        byte[] body = [1, 0, 0, 0, 2, 0, 0, 0, (byte)'h', (byte)'i'];
        Assert.Equal(Fit.Exact, Payload.Match(args, body).Fit);
        Assert.Equal(Fit.Exact, Payload.Match(args, [.. body, 1, 2, 3, 4, 5, 6, 7, 8]).Fit);
        Assert.Equal(Fit.Trailing, Payload.Match(args, [.. body, 1]).Fit);
        Assert.Equal(Fit.Short, Payload.Match(args, body[..6]).Fit);
    }

    [Fact]
    public void Proto_reads_fields_until_a_zero_byte_or_the_end()
    {
        // field 1 varint 300, field 2 bytes "ab", then the 0 terminator and an Int32 after it
        byte[] body = [0x08, 0xac, 0x02, 0x12, 0x02, (byte)'a', (byte)'b', 0x00, 7, 0, 0, 0];
        Assert.Equal((Fit.Exact, 12), Payload.Match(new[] { A("Proto"), A("Int32") }, body));
        Assert.Equal(Fit.Exact, Payload.Match(new[] { A("Proto") }, body[..7]).Fit);
    }
}
