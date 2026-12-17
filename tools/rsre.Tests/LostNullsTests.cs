using Mono.Cecil;
using Rsre;
using Xunit;

namespace Rsre.Tests;

#pragma warning disable CS0169, CS0649
internal struct TwoFields
{
    internal object Ent;
    internal ulong Id;
}

internal class Box<T>
{
    internal T? Held;
}

internal class HoldsLost
{
    internal TwoFields Plug;
    internal TwoFields Kept;
    internal Box<TwoFields>? Boxed;
    internal Box<int>? Plain;
    internal List<TwoFields>? Many;
    internal object? Other;
    internal int Count;

    internal TwoFields Lent => Plug;
    internal Box<int>? Made { get; set; }

    internal object ReadsPlug() => Plug.Ent;
    internal void WritesPlug() => Plug = default;
    internal ulong ThroughGetter() => Lent.Id;
    internal object? ReadsOther() => Other;
    internal object? ReadsPlain() => Plain;
    internal object? ReadsMade() => Made;
    internal void Makes() => Made = new Box<int>();
    internal ulong Save() => Kept.Id + (ulong)(Made == null ? 0 : 1);
    internal void Load() => Kept.Id = Made == null ? 0ul : 1;
}

internal class HoldsLostToo : HoldsLost;

public class LostNullsTests
{
    private static readonly string[] Keys =
    [
        "HoldsLost\tPlug", "HoldsLostToo\tPlug", "HoldsLost\tPlug.Id", "HoldsLost\tKept", "HoldsLost\tLent", "HoldsLost\tMade", "HoldsLost\tPlain",
        "HoldsLost\tBoxed.Held", "HoldsLost\tPlain.Held", "HoldsLost\tMany", "HoldsLost\tMany.*", "HoldsLost\tMany.*.Id", "HoldsLost\tOther",
        "HoldsLost\tCount", "HoldsLost\tNoSuch", "NoSuchType\tPlug",
    ];

    private static readonly List<IRow> Rows = LostNulls.All(LoadedBuild.FromModules([ModuleDefinition.ReadModule(typeof(LostNullsTests).Assembly.Location)]), Keys);

    private static List<(string, string)> Reads(string method) =>
        Rows.OfType<LostReadRow>().Where(r => r.Key.Contains("HoldsLost::" + method + "(")).Select(r => (r.Member.Split("::")[1], r.From)).ToList();

    [Fact]
    public void A_key_is_lost_by_the_type_its_path_ends_on() =>
        Assert.Equal(
            ["HoldsLost.Plug", "HoldsLostToo.Plug", "HoldsLost.Kept", "HoldsLost.Lent", "HoldsLost.Made", "HoldsLost.Plain", "HoldsLost.Boxed.Held", "HoldsLost.Many", "HoldsLost.Many.*"],
            Rows.OfType<LostKeyRow>().Select(r => $"{r.Node}.{r.Path}"));

    [Fact]
    public void An_inherited_member_keeps_its_declaring_type() =>
        Assert.EndsWith(".HoldsLost::Plug", Assert.Single(Rows.OfType<LostKeyRow>(), r => r.Node == "HoldsLostToo").Member);

    [Fact]
    public void A_readers_value_comes_from_the_call_the_save_or_the_prefab()
    {
        Assert.Equal([("Plug", "call")], Reads("ReadsPlug"));
        Assert.Contains(("Lent", "prefab"), Reads("ThroughGetter"));
        Assert.Contains(("Plug", "call"), Reads("ThroughGetter"));
        Assert.Empty(Reads("ReadsOther"));
        Assert.Equal([("Plain", "prefab")], Reads("ReadsPlain"));
        Assert.Contains(("Kept", "saved"), Reads("Save"));
        Assert.Equal([("Made", "call")], Reads("ReadsMade"));
    }
}
