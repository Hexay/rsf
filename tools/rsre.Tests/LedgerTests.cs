using Rsre;
using Xunit;

namespace Rsre.Tests;

public class LedgerTests
{
    private static MethodEntry M(string key, string hash = "h", bool generated = false) =>
        new(key, "Asm", key[..key.IndexOf("::", StringComparison.Ordinal)], hash, 1, generated, 0);

    private static BuildIndex Index(string build, params MethodEntry[] methods) =>
        new(build, "", DateTime.UnixEpoch, ["Asm"], methods.ToList());

    private static readonly BuildIndex New = Index("2",
        M("BasePlayer::PlayerInit(Network.Connection)", "a2"),
        M("BasePlayer::Respawn()"),
        M("BasePlayer::get_IsSleeping()"),
        M("BasePlayer::<Respawn>b__#_#()", generated: true),
        M("Network.Visibility.Group::Join(Network.Networkable)"),
        M("Network.Server::OnNewConnection(System.UInt64,System.String)"),
        M("Network.Server::OnNewConnection(Network.Connection)", "c2"),
        M("TerrainHeightMapJobs/HeightMapData::GetHeight01(UnityEngine.Vector2,Unity.Collections.NativeArray`1/ReadOnly<System.Int16>,System.Int32)"),
        M("TerrainHeightMapJobs/HeightMapData::GetHeight01(System.Int32,System.Int32)"),
        M("OBB::Trace(UnityEngine.Ray,UnityEngine.RaycastHit&,System.Single)"),
        M("OBB::Trace(UnityEngine.Ray,System.Single)"),
        M("Checksum::Add(System.Int32)"),
        M("Checksum::Get()"),
        M("A.Server::Run()"),
        M("B.Server::Run()"),
        M("TimeCachedValue`1::Get(System.Boolean)"),
        M("SpawnDistribution::.ctor(System.Int32)"),
        M("Item::Facepunch.Pool.IPooled.EnterPool()"),
        M("BasePlayer::CanBuild(System.Boolean)"),
        M("Rb::Move(System.Nullable`1<System.Single>,UnityEngine.Vector3&)"),
        M("Q::Sum(System.Single[])"),
        M("Q::Sum(System.Int32)"),
        M("BasePlayer::<ConnectedPlayersUpdate>g__UpdateMetabolism|#_#(System.Single)", generated: true),
        M("BaseAIBrain::IAISleepable.SleepAI()"),
        M("BaseNetworkable::GetNetworkTime(BaseNetworkable/ThreadSafeTime& modreq(System.Runtime.InteropServices.InAttribute))"),
        M("BaseNetworkable::GetNetworkTime()"),
        M("UnityEngine.Vector3::Dot(UnityEngine.Vector3,UnityEngine.Vector3)"),
        M("UnityEngine.Vector3::Dot(UnityEngine.Vector3&,UnityEngine.Vector3&)"),
        M("Pool::Get(Prefab`1<T>,System.Int32)"),
        M("Pool::Get(System.String)"));

    private static PortTag Tag(string line) => PortTags.Parse(line, "x.rs", 1)!;

    private static Resolution Resolve(string line) => new TagResolver(New).Resolve(Tag(line));

    [Theory]
    [InlineData("/// port: BasePlayer.PlayerInit — owner, flags", "BasePlayer.PlayerInit", null)]
    [InlineData("    /// port: TerrainHeightMap.GetHeight(Vector3) — world x/z", "TerrainHeightMap.GetHeight", "Vector3")]
    [InlineData("/// port: BasePlayer.SendSnapshots (one entity)", "BasePlayer.SendSnapshots", null)]
    [InlineData("/// port: ServerMgr.OnPlayerTick → BasePlayer.OnReceivedTick", "ServerMgr.OnPlayerTick", null)]
    [InlineData("/// port: Checksum (Facepunch.System)", "Checksum", null)]
    [InlineData("/// port: ScientistBrain+CoverState.StateEnter — x", "ScientistBrain+CoverState.StateEnter", null)]
    public void Parses_the_first_dotted_token_and_an_attached_hint(string line, string tag, string? hint)
    {
        var t = Tag(line);
        Assert.Equal(tag, t.Tag);
        Assert.Equal(hint, t.Hint is null ? null : string.Join(",", t.Hint));
    }

    [Fact]
    public void Non_tag_lines_are_ignored() => Assert.Null(PortTags.Parse("// port: Foo.Bar", "x.rs", 1));

    [Theory]
    [InlineData("/// port: BearTrap.Arm / Landmine.Arm")]
    [InlineData("/// port: Mathf.Min / Max (float)")]
    [InlineData("/// port: A.B(Item,int) + SetSlot")]
    [InlineData("/// port: A.B, C.D")]
    [InlineData("/// port: A.B and C.D")]
    [InlineData("/// port: A.B / C.D.")]
    public void Several_methods_on_one_line_throw(string line) => Assert.Throws<FormatException>(() => PortTags.Parse(line, "x.rs", 1));

    [Theory]
    [InlineData("/// port: A.Die + OnDied's `Kill(Gib)`")]
    [InlineData("/// port: A.B, then Lerp(src, dst)")]
    [InlineData("/// port: A.B — see C.D / E.F")]
    [InlineData("/// port: A.Band")]
    [InlineData("/// port: CreateEntity + Spawn of a type")]
    [InlineData("/// port: A.B / C.D's lock part")]
    [InlineData("/// port: A.B / C.D(x)'s")]
    public void Prose_after_one_method_parses(string line) => Assert.NotNull(PortTags.Parse(line, "x.rs", 1));

    [Theory]
    [InlineData("/// port: BasePlayer.PlayerInit", "method", "BasePlayer::PlayerInit(Network.Connection)")]
    [InlineData("/// port: Network.Visibility.Group.Join", "method", "Network.Visibility.Group::Join(Network.Networkable)")]
    [InlineData("/// port: Visibility.Group.Join", "method", "Network.Visibility.Group::Join(Network.Networkable)")]
    [InlineData("/// port: Network.Server.OnNewConnection(Connection)", "method", "Network.Server::OnNewConnection(Network.Connection)")]
    [InlineData("/// port: Network.Server.OnNewConnection(ulong,string)", "method", "Network.Server::OnNewConnection(System.UInt64,System.String)")]
    [InlineData("/// port: TerrainHeightMapJobs.HeightMapData.GetHeight01(Vector2,ReadOnly,int)", "method",
        "TerrainHeightMapJobs/HeightMapData::GetHeight01(UnityEngine.Vector2,Unity.Collections.NativeArray`1/ReadOnly<System.Int16>,System.Int32)")]
    [InlineData("/// port: TerrainHeightMapJobs+HeightMapData.GetHeight01(int,int)", "method", "TerrainHeightMapJobs/HeightMapData::GetHeight01(System.Int32,System.Int32)")]
    [InlineData("/// port: OBB.Trace(Ray,out RaycastHit,float)", "method", "OBB::Trace(UnityEngine.Ray,UnityEngine.RaycastHit&,System.Single)")]
    [InlineData("/// port: BasePlayer.IsSleeping", "method", "BasePlayer::get_IsSleeping()")]
    [InlineData("/// port: Network.Server.OnNewConnection(UInt64, String)", "method", "Network.Server::OnNewConnection(System.UInt64,System.String)")]
    [InlineData("/// port: TimeCachedValue.Get", "method", "TimeCachedValue`1::Get(System.Boolean)")]
    [InlineData("/// port: SpawnDistribution..ctor", "method", "SpawnDistribution::.ctor(System.Int32)")]
    [InlineData("/// port: Item.Facepunch.Pool.IPooled.EnterPool", "method", "Item::Facepunch.Pool.IPooled.EnterPool()")]
    [InlineData("/// port: BasePlayer.CanBuild(bool cached)", "method", "BasePlayer::CanBuild(System.Boolean)")]
    [InlineData("/// port: Rb.Move(float?, Vector3)", "method", "Rb::Move(System.Nullable`1<System.Single>,UnityEngine.Vector3&)")]
    [InlineData("/// port: Rb.Move(Nullable`1,out Vector3 v)", "method", "Rb::Move(System.Nullable`1<System.Single>,UnityEngine.Vector3&)")]
    [InlineData("/// port: Q.Sum(params float[] xs)", "method", "Q::Sum(System.Single[])")]
    [InlineData("/// port: BasePlayer.ConnectedPlayersUpdate.UpdateMetabolism", "method", "BasePlayer::<ConnectedPlayersUpdate>g__UpdateMetabolism|#_#(System.Single)")]
    [InlineData("/// port: BaseAIBrain.SleepAI", "method", "BaseAIBrain::IAISleepable.SleepAI()")]
    [InlineData("/// port: BaseNetworkable.GetNetworkTime(in ThreadSafeTime)", "method",
        "BaseNetworkable::GetNetworkTime(BaseNetworkable/ThreadSafeTime& modreq(System.Runtime.InteropServices.InAttribute))")]
    [InlineData("/// port: Vector3.Dot", "method", "UnityEngine.Vector3::Dot(UnityEngine.Vector3,UnityEngine.Vector3)")]
    [InlineData("/// port: Vector3.Dot(Vector3,Vector3)", "method", "UnityEngine.Vector3::Dot(UnityEngine.Vector3,UnityEngine.Vector3)")]
    [InlineData("/// port: Vector3.Dot(in Vector3,in Vector3)", "method", "UnityEngine.Vector3::Dot(UnityEngine.Vector3&,UnityEngine.Vector3&)")]
    [InlineData("/// port: Pool.Get(Prefab,int)", "method", "Pool::Get(Prefab`1<T>,System.Int32)")]
    public void Resolves(string line, string kind, string keys)
    {
        var r = Resolve(line);
        Assert.Null(r.Error);
        Assert.Equal(kind, r.Kind);
        Assert.Equal(keys, string.Join(",", r.Methods.Select(m => m.Key)));
    }

    [Theory]
    [InlineData("/// port: Network.Server.OnNewConnection", "2 overloads")]
    [InlineData("/// port: Server.Run", "ambiguous: A.Server, B.Server")]
    [InlineData("/// port: BasePlayer.Nope", "no such method or type")]
    [InlineData("/// port: BasePlayer.PlayerInit(int)", "no overload matches")]
    [InlineData("/// port: Checksum", "names a type, not a method")]
    [InlineData("/// port: ServerMgr's `SaveRestore.SpawnMapEntities`", "no such method or type")]
    [InlineData("/// port: Network.Visibility.Group", "names a type, not a method")]
    [InlineData("/// port: Pool.Get", "add a hint: (Prefab,int) | (string)")]
    public void Reports_errors(string line, string error) => Assert.Contains(error, Resolve(line).Error);

    [Theory]
    [InlineData("System.Collections.Generic.List`1<UnityEngine.Vector3>", "List")]
    [InlineData("System.Nullable`1<System.Single>", "float?")]
    [InlineData("UnityEngine.Ray&", "ref Ray")]
    [InlineData("BaseNetworkable/ThreadSafeTime& modreq(System.Runtime.InteropServices.InAttribute)", "ref ThreadSafeTime")]
    [InlineData("System.Collections.Generic.Dictionary`2<System.String,System.Collections.Generic.List`1<Item>>[]", "Dictionary[]")]
    public void Hints_spell_short_names_without_generics(string actual, string hint)
    {
        Assert.Equal(hint, MemberQuery.HintOf(actual));
        Assert.True(MemberQuery.ParamsMatch([actual], [hint]));
    }

    [Fact]
    public void A_type_tag_ports_nothing()
    {
        var r = Ledger.Compute(New, [Tag("/// port: Checksum")], null);
        Assert.Equal((0, 1, 0), (r.Resolved, r.Unresolved, r.PortedMethods));
    }

    [Fact]
    public void Generated_methods_are_neither_tag_targets_nor_coverage()
    {
        var r = Ledger.Compute(New, [Tag("/// port: BasePlayer.Respawn")], null);
        Assert.Equal(new Coverage("BasePlayer", 1, 4), r.Types.Single());
    }

    [Fact]
    public void Since_lists_changed_and_removed_ports()
    {
        var old = Index("1",
            M("BasePlayer::PlayerInit(Network.Connection)", "a1"),
            M("Network.Server::OnNewConnection(Network.Connection)", "c2"),
            M("BasePlayer::Gone()"));
        string[] lines = ["/// port: BasePlayer.PlayerInit", "/// port: Network.Server.OnNewConnection(Connection)", "/// port: BasePlayer.Gone"];
        var r = Ledger.Compute(New, lines.Select(Tag).ToList(), old);

        var changed = Assert.Single(r.Changed!);
        Assert.Equal(("BasePlayer::PlayerInit(Network.Connection)", "a1", "a2"), (changed.Key, changed.OldHash, changed.NewHash));
        Assert.Equal("BasePlayer.Gone", Assert.Single(r.Removed!).Tag);
        Assert.Equal(1, r.Unresolved);
    }

    [Theory]
    [InlineData("BasePlayer", "(global)")]
    [InlineData("Network.Visibility.Group", "Network.Visibility")]
    [InlineData("TerrainHeightMapJobs/HeightMapData", "(global)")]
    [InlineData("Facepunch.Network.Raknet.Server/Peer", "Facepunch.Network.Raknet")]
    public void Namespace_is_the_outer_types(string type, string ns) => Assert.Equal(ns, Ledger.Namespace(type));
}
