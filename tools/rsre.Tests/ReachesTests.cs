using Mono.Cecil;
using Rsre;
using Xunit;

namespace Rsre.Tests;

internal class ReachBase<T>
{
    public static bool Setting;
    public bool ReachAuto { get; set; }

    public virtual bool Over() => false;
    public bool CallsOver() => Over();
    public bool CallsThat() => CallsOver();
    public bool ReadsAuto() => ReachAuto;
}

internal class ReachSub : ReachBase<int>
{
    public override bool Over() => ReachBase<int>.Setting;
    public bool Direct() => Over();
    public bool Delegate() => new Func<bool>(Direct)();
    public bool OtherInstance() => ReachBase<long>.Setting;
}

public class ReachesTests
{
    private static readonly LoadedBuild Build = LoadedBuild.FromModules([ModuleDefinition.ReadModule(typeof(ReachesTests).Assembly.Location)]);
    private static readonly List<ReachRow> Rows = Reaches.Of(Build, "Rsre.Tests.ReachBase`1<System.Int32>::Setting").Cast<ReachRow>().ToList();

    [Theory]
    [InlineData("ReachSub::Over", 0, 0)]
    [InlineData("ReachBase`1::CallsOver", 1, 1)]
    [InlineData("ReachBase`1::CallsThat", 2, 1)]
    public void A_read_is_followed_back_through_calls_and_overrides(string name, int calls, int over)
    {
        var row = Assert.Single(Rows, r => r.Key.Contains(name + "("));
        Assert.Equal((calls, over), (row.Calls, row.Virtual));
    }

    [Fact]
    public void A_delegate_made_counts_as_a_call() => Assert.Contains(Rows, r => r.Key.Contains("ReachSub::Delegate("));

    [Fact]
    public void Another_instance_of_the_generic_type_is_another_static() => Assert.DoesNotContain(Rows, r => r.Key.Contains("OtherInstance"));

    [Theory]
    [InlineData("Setting", "CallsOver", true)]
    [InlineData("Setting", "CallsThat", false)]
    [InlineData("Setting", "OtherInstance", true)]
    [InlineData("ReachAuto", "ReadsAuto", true)]
    [InlineData("ReachAuto", "CallsOver", false)]
    public void A_name_is_read_by_calls_or_an_override_called_directly(string name, string method, bool reads) =>
        Assert.Equal(reads, Reaches.Names(Build, [name]).Cast<NamedReachRow>().Any(r => r.Name == name && r.Row.Key.Contains($"::{method}(")));
}
