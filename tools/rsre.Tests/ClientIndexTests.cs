using Rsre;
using Xunit;

namespace Rsre.Tests;

public class ClientIndexTests
{
    private static MethodEntry M(string asm, string key) =>
        new(key, asm, key[..key.IndexOf("::", StringComparison.Ordinal)], "h", 1, false, 0);

    private static BuildIndex Index(string dir, string asm, params string[] keys) =>
        new("1", dir, DateTime.UnixEpoch, [asm], keys.Select(k => M(asm, k)).ToList());

    private static readonly BuildIndex Server = Index("C:/x/Managed", "Assembly-CSharp", "BasePlayer::Respawn()", "Image::Load()");
    private static readonly BuildIndex Client = Index("C:/x/Managed/", "UnityEngine.UI", "UnityEngine.UI.Image::SetNativeSize()", "UnityEngine.UI.LayoutRebuilder::Rebuild()");

    private static PortTag Tag(string line) => PortTags.Parse(line, "x.rs", 1)!;

    [Fact]
    public void Assembly_lists_are_disjoint()
    {
        var client = Snapshot.AssemblyList(client: true);
        Assert.Contains("Facepunch.Flexbox", client);
        Assert.Empty(client.Intersect(Snapshot.AssemblyList(client: false)));
        Assert.Equal(client.Length, client.Distinct().Count());
    }

    [Fact]
    public void WithClient_appends_and_refuses_another_install()
    {
        var merged = Server.WithClient(Client);
        Assert.Equal(["Assembly-CSharp", "UnityEngine.UI"], merged.Assemblies);
        Assert.Equal(4, merged.Methods.Count);
        Assert.Equal(2, merged.WithClient(Client).Methods.Count(m => m.Assembly == "UnityEngine.UI"));
        Assert.Throws<InvalidOperationException>(() => Server.WithClient(Client with { ManagedDir = "C:/other/Managed" }));
    }

    [Fact]
    public void Ledger_resolves_client_tags_without_counting_them()
    {
        PortTag[] tags = [Tag("/// port: BasePlayer.Respawn"), Tag("/// port: LayoutRebuilder.Rebuild"), Tag("/// port: Image.Load")];
        var alone = Ledger.Compute(Server, tags, null);
        var with = Ledger.Compute(Server, tags, null, Client);

        Assert.Equal((2, 1), (alone.Resolved, alone.Unresolved));
        Assert.Equal((3, 0), (with.Resolved, with.Unresolved));
        Assert.Equal((alone.PortedMethods, alone.TotalMethods), (with.PortedMethods, with.TotalMethods));
        Assert.Equal((2, 2), (with.PortedMethods, with.TotalMethods));
        // the server's Image wins: the client's same-named type must not make a server tag ambiguous
        Assert.Equal(["Image::Load()"], with.Tags[2].Keys);
        Assert.Equal(alone.Types, with.Types);
    }
}
