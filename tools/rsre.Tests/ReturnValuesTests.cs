using Mono.Cecil;
using Rsre;
using Xunit;

namespace Rsre.Tests;

#pragma warning disable CS0414
internal class Returning
{
    internal enum Mode { A, B }

    private int _n;

    private static bool Other() => true;

    public bool JustFalse() => false;
    public object? JustNull() => null;
    public float JustOne() => 1f;

    public bool WritesThenFalse()
    {
        _n = 1;
        return false;
    }

    public bool FalseEitherWay(bool x)
    {
        if (x)
        {
            _n = 2;
            return false;
        }
        return false;
    }

    public bool Both(bool x)
    {
        if (x) return true;
        _n = 3;
        return false;
    }

    public bool FromLocal(int n)
    {
        var found = false;
        for (var i = 0; i < n; i++)
            if (i == 7) found = true;
        return found;
    }

    public bool LocalByRef()
    {
        var found = false;
        Set(ref found);
        return found;
    }

    private static void Set(ref bool b) => b = true;

    public bool Calls() => Other();
    public bool Compares(int n) => n > 3;
    public Mode Picks(bool x) => x ? Mode.A : Mode.B;
    public Mode OnlyB(bool x) => x ? Mode.B : Mode.B;
    public int Counts() => _n;
    public void Nothing() { }
}

public class ReturnValuesTests
{
    private static readonly List<ReturnValuesRow> Rows =
        ReturnValues.All(LoadedBuild.FromModules([ModuleDefinition.ReadModule(typeof(ReturnValuesTests).Assembly.Location)])).Cast<ReturnValuesRow>().ToList();

    [Theory]
    [InlineData("JustFalse", "bool", "constant")]
    [InlineData("JustNull", "other", "constant")]
    [InlineData("JustOne", "other", "constant")]
    [InlineData("WritesThenFalse", "bool", "one")]
    [InlineData("FalseEitherWay", "bool", "one")]
    [InlineData("Both", "bool", "many")]
    [InlineData("FromLocal", "bool", "many")]
    [InlineData("LocalByRef", "bool", "many")]
    [InlineData("Calls", "bool", "many")]
    [InlineData("Compares", "bool", "many")]
    [InlineData("Picks", "enum", "many")]
    [InlineData("OnlyB", "enum", "one")]
    [InlineData("Counts", "other", "many")]
    public void A_method_is_constant_one_valued_or_neither(string name, string type, string values)
    {
        var row = Assert.Single(Rows, r => r.Key.Contains("Returning::" + name + "("));
        Assert.Equal((type, values), (row.Type, row.Values));
    }

    [Fact]
    public void A_void_method_returns_nothing() => Assert.DoesNotContain(Rows, r => r.Key.Contains("Returning::Nothing("));
}
