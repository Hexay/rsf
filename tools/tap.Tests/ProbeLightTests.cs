using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Xunit;

public class LightFixture
{
    public int Field = 1;

    [MethodImpl(MethodImplOptions.NoInlining)]
    public int Deep(int x) => x + 1;

    [MethodImpl(MethodImplOptions.NoInlining)]
    public int Hot(int x) => Deep(x) * 2;

    [MethodImpl(MethodImplOptions.NoInlining)]
    public int Calls(int n)
    {
        var sum = 0;
        for (var i = 0; i < n; i++) sum += Hot(i);
        return sum;
    }
}

/// Under a full record a callee past its own limit is still recorded, args and return only, so the caller's calls are whole.
public class ProbeLightTests : ArmedTap
{
    public ProbeLightTests() => Arm(3, string.Concat(new[] { ("Deep", 1), ("Hot", 2), ("Calls", 2) }.Select(p => $@"
        [[probe]]
        fn = ""LightFixture.{p.Item1}""
        ret = true
        max = {p.Item2}
        state = [""Field""]")));

    private static string Kind(JsonElement r) =>
        r.TryGetProperty("skip", out _) ? "skip" : r.TryGetProperty("light", out _) ? "light" : r.TryGetProperty("pre", out _) ? "full" : "?";

    private static IEnumerable<string> Lines(IEnumerable<JsonElement> records) =>
        records.Select(r => $"{r.GetProperty("fn").GetString().Split('.')[1]} {r.GetProperty("depth")} {Kind(r)}");

    [Fact]
    public void ACalleePastItsLimitIsLightUnderAFullRecordOnly()
    {
        var f = new LightFixture();
        f.Calls(3);
        f.Hot(9);
        Assert.Equal(0, F("_depth").GetValue(null));
        Assert.Equal(0, F("_open").GetValue(null));
        Assert.Null(F("_top").GetValue(null));
        var rs = Records();
        Assert.Empty(Warnings);
        Assert.Equal(new[]
        {
            "Deep 2 full", "Hot 1 full", "Deep 2 light", "Hot 1 full", "Deep 2 skip", "Hot 1 light", "Calls 0 full",
        }, Lines(rs));
        Assert.Equal("{\"x\":2,\"ret\":6}", rs[5].GetProperty("v").GetRawText());
        Assert.False(rs[5].TryGetProperty("pre", out _));
        Assert.False(rs[5].TryGetProperty("post", out _));
    }

    [Fact]
    public void FullRecordsNameTheMap()
    {
        World.Size = 2000;
        World.Seed = 2026;
        F("_map").SetValue(null, ",\"map\":{\"size\":2000,\"seed\":2026,\"level\":\"x\"}"); // World.Name needs the engine
        try
        {
            new LightFixture().Calls(3);
            Assert.All(Records(), r => Assert.Equal(Kind(r) == "full", r.TryGetProperty("map", out _)));
        }
        finally
        {
            F("_map").SetValue(null, null);
            World.Size = 0;
        }
    }

    [Fact]
    public void AHotCalleeEndsInSkipLines()
    {
        new LightFixture().Calls(300);
        var hot = Records().Where(r => r.GetProperty("fn").GetString() == "LightFixture.Hot").Select(Kind).ToArray();
        Assert.Equal((2, 256, 42), (hot.Count(k => k == "full"), hot.Count(k => k == "light"), hot.Count(k => k == "skip")));
    }
}
