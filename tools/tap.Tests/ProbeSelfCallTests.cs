using System;
using System.Linq;
using System.Runtime.CompilerServices;
using HarmonyLib;
using Xunit;

public class SelfCallFixture
{
    public ulong Id = 42;
    public BaseEntity Ent;

    /// Two game calls, one to each accessor the snapshots use themselves.
    public bool Reads(BaseEntity e) => e.IsDestroyed && BaseNetworkable.serverEntities.Find(new NetworkableId(Id)) == null;

    public int ReadsNothing(BaseEntity e) => 5;
}

/// Snapshots read the game through getters that may be probed: those calls leave no line, use up no `max` and don't
/// nest, while the game's own calls to the same methods are recorded.
public class ProbeSelfCallTests : ArmedTap
{
    private const string Snapshots = @"
        state = [""Ent.IsDestroyed""]
        graph = [""Id""]
        save = true";

    // accessors first: a caller patched before them is compiled with them inlined
    public ProbeSelfCallTests() => Arm(4, @"
        [[probe]]
        fn = ""BaseNetworkable.get_IsDestroyed""
        ret = true
        max = 2
        statics = [""BaseNetworkable.serverEntities""]
        [[probe]]
        fn = ""BaseNetworkable.EntityRealm.Find""
        max = 2
        statics = [""BaseNetworkable.serverEntities""]
        [[probe]]
        fn = ""SelfCallFixture.Reads""" + Snapshots + @"
        [[probe]]
        fn = ""SelfCallFixture.ReadsNothing""" + Snapshots);

    [Fact]
    public void OnlyTheGamesCallsAreRecorded()
    {
        var e = (BaseEntity)RuntimeHelpers.GetUninitializedObject(typeof(BaseEntity));
        AccessTools.PropertySetter(typeof(BaseNetworkable), "IsDestroyed").Invoke(e, new object[] { true });
        var f = new SelfCallFixture { Ent = e };
        for (var i = 0; i < 2; i++)
        {
            Assert.True(f.Reads(e));
            Assert.Equal(5, f.ReadsNothing(e));
        }
        Assert.Equal(0, F("_depth").GetValue(null));
        Assert.Equal(0, F("_open").GetValue(null));
        Assert.Equal(0L, F("_maxed").GetValue(null));

        var records = Records();
        Assert.Empty(Warnings);
        var one = new[] { ("get_IsDestroyed", 1, false), ("Find", 1, false), ("Reads", 0, false), ("ReadsNothing", 0, false) };
        Assert.Equal(one.Concat(one), records.Select(r => (r.GetProperty("fn").GetString().Split('.').Last(),
            r.GetProperty("depth").GetInt32(), r.TryGetProperty("skip", out _))));
        Assert.Contains("\"destroyed\":true", records[2].GetRawText());
    }
}
