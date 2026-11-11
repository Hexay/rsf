using Rsre.Packet;
using Xunit;

namespace Rsre.Tests;

public class PacketTests
{
    private const string Toml = """
        # header
        [closure]
        depth = 3
        shared = ["BaseNetworkable.*", # trailing comment
          "Item.*"]

        [[system]]
        name = "electricity"
        types = ["IOEntity+", "WireTool"]
        entries = ["IOEntity.ProcessQueue"]

        [[system]]
        name = "spawn"
        types = ["SpawnHandler"]

        [[pin]]
        name = "world"
        methods = ["SpawnGroup.Spawn*"]
        """;

    [Fact]
    public void ParsesSystemsSubset()
    {
        var path = Path.GetTempFileName();
        File.WriteAllText(path, Toml);
        var cfg = SystemsConfig.Load(path);
        File.Delete(path);
        Assert.Equal(3, cfg.Depth);
        Assert.Equal(["BaseNetworkable.*", "Item.*"], cfg.Shared);
        Assert.Equal(["electricity", "spawn"], cfg.Systems.Select(s => s.Name));
        Assert.Equal(["IOEntity+", "WireTool"], cfg.Systems[0].Types);
        Assert.Equal(["IOEntity.ProcessQueue"], cfg.Systems[0].Entries);
        Assert.Empty(cfg.Systems[1].Convars);
        Assert.Equal("world", cfg.Pins.Single().Name);
    }

    [Theory]
    [InlineData("SpawnGroup.SpawnInitial", true)]
    [InlineData("Rust.SpawnGroup.Spawn", true)]
    [InlineData("MySpawnGroup.Spawn", false)]
    [InlineData("SpawnGroup.Fill", false)]
    public void GlobsMatchTrailingTypeParts(string dotted, bool hit) =>
        Assert.Equal(hit, new Globs(["SpawnGroup.Spawn*"]).Match(dotted));

    [Fact]
    public void EmptyGlobsMatchNothing() => Assert.False(new Globs([]).Match("A.B"));
}
