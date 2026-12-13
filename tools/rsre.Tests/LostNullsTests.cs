using Mono.Cecil;
using Rsre;
using Xunit;

namespace Rsre.Tests;

#pragma warning disable CS0169, CS0649
internal struct EntityRef
{
    internal object Ent;
    internal ulong Id;
}

internal class HoldsRef
{
    internal EntityRef Plug;
    internal EntityRef Kept;
    internal List<EntityRef>? Many;
    internal object? Other;

    internal EntityRef Lent => Plug;

    internal object ReadsPlug() => Plug.Ent;
    internal ulong ThroughGetter() => Lent.Id;
    internal object? ReadsOther() => Other;
    internal ulong Save() => Kept.Id;
    internal void Load() => Kept.Id = 1;
}

internal class HoldsRefToo : HoldsRef;

internal class Namesake
{
    internal object? Plug;
}

public class LostNullsTests
{
    private static readonly List<IRow> Rows = LostNulls.All(LoadedBuild.FromModules([ModuleDefinition.ReadModule(typeof(LostNullsTests).Assembly.Location)]));

    private static LostMemberRow Member(string name) => Assert.Single(Rows.OfType<LostMemberRow>(), r => r.Member == name);

    private static List<(string, bool)> Reads(string method) =>
        Rows.OfType<LostReadRow>().Where(r => r.Key.Contains("HoldsRef::" + method + "(")).Select(r => (r.Member, r.Saved)).ToList();

    [Fact]
    public void A_member_goes_by_its_type_on_each_holder()
    {
        Assert.Equal(("EntityRef", "HoldsRef,HoldsRefToo"), (Member("Plug").Type, Member("Plug").Holders));
        Assert.Equal("List<EntityRef>", Member("Many").Type);
        Assert.DoesNotContain(Rows.OfType<LostMemberRow>(), r => r.Member == "Other");
    }

    [Fact]
    public void A_reader_is_found_directly_and_through_a_getter()
    {
        Assert.Equal([("Plug", false)], Reads("ReadsPlug"));
        Assert.Equal([("Lent", false), ("Plug", false)], Reads("ThroughGetter"));
        Assert.Empty(Reads("ReadsOther"));
        Assert.Equal([("Kept", true)], Reads("Save"));
    }
}
