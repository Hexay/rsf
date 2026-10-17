using Mono.Cecil;
using Rsre;
using Xunit;

namespace Rsre.Tests;

/// <summary>Methods whose IL the tests hash. Pairs differ only in what the test name says.</summary>
public static class Fixtures
{
    public static int Run(Func<int> f) => f();

    // Lambda names embed the owner's name, so "same body, different ordinal" needs an overload.
    public static int LambdaOne() => Run(() => 1);
    public static int LambdaOne(int unused) => Run(() => 1);
    public static int LambdaTwo() => Run(() => 2);

    public static int Branchy(int x) => x > 0 ? x : -x;
    public static int BranchyAgain(int x) => x > 0 ? x : -x;

    public static async Task<int> AsyncOne() { await Task.Yield(); return 1; }
    public static async Task<int> AsyncTwo() { await Task.Yield(); return 2; }
}

public class IlHasherTests
{
    private static readonly ModuleDefinition Module = ModuleDefinition.ReadModule(typeof(Fixtures).Assembly.Location);
    private static readonly TypeDefinition FixtureType = Module.GetType(typeof(Fixtures).FullName);

    private static string HashOf(string name, int parameters = 0) =>
        IlHasher.Hash(FixtureType.Methods.Single(m => m.Name == name && m.Parameters.Count == parameters));

    [Fact]
    public void Identical_bodies_hash_equal_despite_different_lambda_ordinals() =>
        Assert.Equal(HashOf(nameof(Fixtures.LambdaOne)), HashOf(nameof(Fixtures.LambdaOne), parameters: 1));

    [Fact]
    public void A_changed_lambda_body_changes_its_owner() =>
        Assert.NotEqual(HashOf(nameof(Fixtures.LambdaOne)), HashOf(nameof(Fixtures.LambdaTwo)));

    [Fact]
    public void Branch_offsets_do_not_leak_into_the_hash() =>
        Assert.Equal(CanonicalOf(nameof(Fixtures.Branchy)), CanonicalOf(nameof(Fixtures.BranchyAgain)));

    private static string CanonicalOf(string name) => IlHasher.Canonical(FixtureType.Methods.Single(m => m.Name == name));

    [Fact]
    public void Async_state_machine_body_is_folded_into_the_stub() =>
        Assert.NotEqual(HashOf(nameof(Fixtures.AsyncOne)), HashOf(nameof(Fixtures.AsyncTwo)));

    [Theory]
    [InlineData("<>c__DisplayClass12_0", "<>c__DisplayClass#_#")]
    [InlineData("Foo::<Spawn>b__3_0()", "Foo::<Spawn>b__#_#()")]
    [InlineData("<Run>d__5", "<Run>d__#")]
    [InlineData("<M>g__Local|5_0", "<M>g__Local|#_#")]
    [InlineData("System.Collections.Generic.List`1<System.Int32>", "System.Collections.Generic.List`1<System.Int32>")]
    public void Normalize_wildcards_only_generated_ordinals(string input, string expected) =>
        Assert.Equal(expected, IlHasher.Normalize(input));
}
