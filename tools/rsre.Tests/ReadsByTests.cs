using Mono.Cecil;
using Rsre;
using Xunit;

namespace Rsre.Tests;

internal class BaseNetworkable
{
    public int Own;
    public BaseNetworkable? Other;

    public virtual int Power(int x) => 0;
    public int OnThis(bool b) => Power(Own + 1);
    public int OnOther() => Other!.Power(Own);
    public int AfterBranch(bool b) => Power(b ? Own : 0);
    public int Calls(Func<int> f) => f();
    public void Scoped() { using var s = new ReadsScope(); }
}

internal struct ReadsScope : IDisposable
{
    public static int Closing;
    public readonly void Dispose() => Closing++;
}

internal class ReadsPlain : BaseNetworkable
{
    public int Plain;
    public override int Power(int x) => Plain;
}

internal class ReadsRadio : BaseNetworkable
{
    public static int Listeners;
    public override int Power(int x) => Listeners;
}

public class ReadsByTests
{
    private static readonly LoadedBuild Build = LoadedBuild.FromModules([ModuleDefinition.ReadModule(typeof(ReadsByTests).Assembly.Location)]);

    private static ReadsByRow Row(string method, string self, string around)
    {
        var key = Build.Methods.Where(m => m.DeclaringType.Name == nameof(BaseNetworkable) && m.Name == method).Select(Build.KeyOf).Single();
        return Assert.Single(ReadsBy.All(Build, [$"{key}\t{self}\t{around}"]).Cast<ReadsByRow>(), r => r.Key == key);
    }

    [Fact]
    public void A_call_on_this_runs_its_own_types_override_only()
    {
        var row = Row("OnThis", "ReadsPlain", "ReadsPlain,ReadsRadio");
        Assert.Equal(["Own", "Plain"], row.Direct);
        Assert.Empty(row.Override);
    }

    [Theory]
    [InlineData("ReadsPlain", new[] { "Plain" })]
    [InlineData("ReadsPlain,ReadsRadio", new[] { "Listeners", "Plain" })]
    public void A_call_on_another_object_runs_the_overrides_around(string around, string[] reads)
    {
        var row = Row("OnOther", "ReadsPlain", around);
        Assert.Equal(["Other", "Own"], row.Direct);
        Assert.Equal(reads, row.Override);
    }

    [Fact]
    public void A_receiver_past_a_branch_counts_as_another_object() => Assert.Equal(["Plain"], Row("AfterBranch", "ReadsPlain", "ReadsPlain").Override);

    [Fact]
    public void A_using_scopes_dispose_is_followed() => Assert.Contains("Closing", Row("Scoped", "ReadsPlain", "ReadsPlain").Direct);

    [Fact]
    public void A_delegate_call_is_marked() => Assert.True(Row("Calls", "ReadsPlain", "ReadsPlain").Invokes);
}
