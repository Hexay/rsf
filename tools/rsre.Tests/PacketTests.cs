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
        """;

    // pins come from the pins.toml beside systems.toml
    private const string PinsToml = """
        [pins]
        "world" = ["SpawnGroup.Spawn*"]
        """;

    [Fact]
    public void ParsesSystemsSubset()
    {
        var dir = Directory.CreateTempSubdirectory("rsre-systems-").FullName;
        var path = Path.Combine(dir, "systems.toml");
        File.WriteAllText(path, Toml);
        File.WriteAllText(Path.Combine(dir, "pins.toml"), PinsToml);
        var cfg = SystemsConfig.Load(path);
        Directory.Delete(dir, true);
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

    public class AutoProps
    {
        public float SpawnRadius { get; private set; }
        public static int Count { get; set; }
        private float _shown;
        public float Shown { get => _shown * 2f; set => _shown = value; }
    }

    [Theory]
    [InlineData("<SpawnRadius>k__BackingField", true)]
    [InlineData("<Count>k__BackingField", true)]
    [InlineData("_shown", false)]
    public void AutoPropertyBackingFieldsCount(string field, bool auto)
    {
        var t = Mono.Cecil.ModuleDefinition.ReadModule(typeof(AutoProps).Assembly.Location).GetType(typeof(AutoProps).FullName!.Replace('+', '/'));
        Assert.Equal(auto, MethodFacts.IsAutoBacking(t.Fields.Single(f => f.Name == field)));
    }
}
