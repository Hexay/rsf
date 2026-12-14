using System;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Xunit;

public struct Big
{
    public int A;
    public bool B;
}

public class OutFixture
{
    [MethodImpl(MethodImplOptions.NoInlining)]
    public bool Finds(int x, out int res, ref string text, in int given, out Big big, out BaseEntity none)
    {
        if (x < 0) throw new InvalidOperationException();
        res = x * 2;
        text += "!";
        big = new Big { A = x, B = true };
        none = null;
        return true;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public void Fills(out float f) => f = 1f;

    [MethodImpl(MethodImplOptions.NoInlining)]
    public string Calls(int n)
    {
        var text = "a";
        for (var i = 0; i < n; i++)
        {
            Finds(i + 1, out var res, ref text, 7, out var big, out _);
            text += res + big.A;
        }
        Fills(out _);
        return text;
    }
}

/// What a call hands back through `out` and `ref` params is recorded beside the entry's args.
public class ProbeOutTests : ArmedTap
{
    public ProbeOutTests() => Arm(3, string.Concat(new[] { "Finds", "Fills", "Calls" }.Select(f => $@"
        [[probe]]
        fn = ""OutFixture.{f}""
        ret = true
        max = 1
        state = []
        save = true")));

    private static string Out(JsonElement r) => r.TryGetProperty("out", out var o) ? o.GetRawText() : null;

    [Fact]
    public void FullAndLightRecordsHoldTheExitValues()
    {
        Assert.Equal("a!3!6", new OutFixture().Calls(2));
        var rs = Records();
        Assert.Empty(Warnings);
        var finds = rs.Where(r => r.GetProperty("fn").GetString() == "OutFixture.Finds").ToArray();
        Assert.Equal(new[] { false, true }, finds.Select(r => r.TryGetProperty("light", out _)));
        Assert.Equal("{\"res\":2,\"text\":\"a!\",\"big\":{\"A\":1,\"B\":true},\"none\":null}", Out(finds[0]));
        Assert.Equal("{\"res\":4,\"text\":\"a!3!\",\"big\":{\"A\":2,\"B\":true},\"none\":null}", Out(finds[1]));
        Assert.Equal("{\"x\":1,\"text\":\"a\",\"given\":7,\"ret\":true}", finds[0].GetProperty("v").GetRawText());
        Assert.Equal("{\"f\":\"0x3f800000\"}", Out(rs.Single(r => r.GetProperty("fn").GetString() == "OutFixture.Fills")));
        Assert.Null(Out(rs.Single(r => r.GetProperty("fn").GetString() == "OutFixture.Calls")));
    }

    [Fact]
    public void AThrowHandsNothingBack()
    {
        var text = "a";
        Assert.Throws<InvalidOperationException>(() => new OutFixture().Finds(-1, out _, ref text, 0, out _, out _));
        Assert.Null(Out(Assert.Single(Records())));
    }
}
