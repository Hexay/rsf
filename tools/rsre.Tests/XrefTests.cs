using System.Text.RegularExpressions;
using Mono.Cecil;
using Rsre;
using Xunit;

namespace Rsre.Tests;

public class XrefTests
{
    private static readonly LoadedBuild Build = LoadedBuild.FromModules([ModuleDefinition.ReadModule(typeof(XrefTests).Assembly.Location)]);

    private static List<RefRow> Refs(List<IRow> rows) => rows.Cast<RefRow>().ToList();

    [Fact]
    public void Callers_attribute_lambda_sites_to_the_owner_and_overload_filter_applies()
    {
        var all = Refs(Xref.Callers(Build, MemberQuery.Parse("BaseEntity::Hurt")));
        Assert.Contains(all, r => r.From == "BaseEntity::RPC_Pickup()" && r.To == "BaseEntity::Hurt(System.Single)");
        var two = Refs(Xref.Callers(Build, MemberQuery.Parse("BaseEntity::Hurt(float,bool)")));
        Assert.Empty(two);
    }

    [Fact]
    public void Writes_inside_a_lambda_count_for_the_declaring_method()
    {
        var froms = Refs(Xref.FieldAccess(Build, MemberQuery.Parse("BaseEntity::_health"), writes: true)).Select(r => r.From).ToList();
        Assert.Contains("BaseEntity::Hurt(System.Single)", froms);
        Assert.Contains("BaseEntity::Hurt(System.Single,System.Boolean)", froms);
        Assert.Contains("BaseEntity::set_Health(System.Single)", froms);
        Assert.DoesNotContain(froms, f => f.Contains('<'));
    }

    [Fact]
    public void Reads_exclude_pure_writes()
    {
        var froms = Refs(Xref.FieldAccess(Build, MemberQuery.Parse("BaseEntity::_health"), writes: false)).Select(r => r.From).ToList();
        Assert.Contains("BaseEntity::get_Health()", froms);
        Assert.DoesNotContain("BaseEntity::set_Health(System.Single)", froms);
    }

    [Fact]
    public void Star_member_matches_every_member_of_the_type()
    {
        var callers = Refs(Xref.Callers(Build, MemberQuery.Parse("BaseEntity::*"))).Select(r => r.To).ToList();
        Assert.Contains("BaseEntity::Hurt(System.Single)", callers);
        var writes = Refs(Xref.FieldAccess(Build, MemberQuery.Parse("BaseEntity::*"), writes: true)).Select(r => r.To).ToList();
        Assert.Contains("BaseEntity::_health", writes);
    }

    [Fact]
    public void Callees_include_folded_lambda_bodies() =>
        Assert.Contains(Refs(Xref.Callees(Build, MemberQuery.Parse("BaseEntity::Hurt(Single)"))), r => r.To.StartsWith("System.Array::ForEach"));

    [Fact]
    public void Subclasses_are_transitive_with_depth()
    {
        var rows = Xref.Subclasses(Build, "BaseEntity").Cast<TypeRow>().ToList();
        Assert.Contains(rows, r => r is { Type: "BaseCombatEntity", Depth: 1 });
        Assert.Contains(rows, r => r is { Type: "BasePlayer", Base: "BaseCombatEntity", Depth: 2 });
    }

    [Fact]
    public void Strings_report_the_containing_method() =>
        Assert.Contains(Xref.Strings(Build, new Regex("^hello")).Cast<StringRow>(), r => r.Method == "BaseEntity::RPC_Unguarded()");

    [Fact]
    public void Convars_carry_factory_name_help_flags_and_static_default()
    {
        var rows = Convars.All(Build).Cast<ConvarRow>().ToDictionary(r => r.Name);
        Assert.Equal(("max players", "500", "Int32"), (rows["server.maxplayers"].Help, rows["server.maxplayers"].Default, rows["server.maxplayers"].ValueType));
        Assert.Equal("true", rows["server.pve"].Default);
        Assert.Contains("Saved", rows["server.pve"].Flags);
        Assert.Equal("\"rsre\"", rows["server.hostname"].Default);
        Assert.Equal(["ServerVar", "ClientVar"], rows["server.hostname"].Attributes);
        Assert.Equal("command", rows["server.restart"].Kind);
    }

    [Fact]
    public void Rpcs_list_guards_with_arguments_and_verify_hash_against_dispatch()
    {
        var rows = Rpcs.All(Build).Cast<RpcRow>().ToDictionary(r => r.Name);
        Assert.Equal(["MaxDistance(3, CheckParent=true)", "FromOwner"], rows["RPC_Pickup"].Guards);
        Assert.Empty(rows["RPC_Unguarded"].Guards);
        Assert.True(rows["ClientKeepConnectionAlive"].Dispatched);
        Assert.False(rows["RPC_Pickup"].Dispatched);
    }

    [Theory]
    [InlineData("ClientKeepConnectionAlive", 935768323u)]
    [InlineData("clientkeepconnectionalive", 935768323u)]
    [InlineData("", 0u)]
    public void ManifestHash_is_md5_of_the_lowercased_name(string name, uint expected) =>
        Assert.Equal(expected, Rpcs.ManifestHash(name));
}
