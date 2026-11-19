using Rsre.Packet;
using Xunit;

namespace Rsre.Tests;

public class QueueTests
{
    [Fact]
    public void OrdersCalleesFirstWithCyclesGrouped()
    {
        var edges = new Dictionary<string, string[]>
        {
            ["A"] = ["B"], ["B"] = ["C"], ["C"] = ["B", "D"], ["D"] = [], ["E"] = [],
        };
        var waiters = new Dictionary<string, string[]> { ["D"] = ["p1", "p2"], ["E"] = ["p1"], ["B"] = ["p3"], ["C"] = ["p3"] };
        var q = QueueGraph.Order(edges, k => waiters.GetValueOrDefault(k) ?? []);

        Assert.Equal(["D", "B+C", "E", "A"], q.Select(s => string.Join("+", s.Members)));
        Assert.Equal([0, 1, 0, 2], q.Select(s => s.Level));
        Assert.Equal([2, 1, 1, 0], q.Select(s => s.Waits));
        Assert.Equal([true, false, true, false], q.Select(s => s.Ready));
    }

    [Fact]
    public void SelfContainedCycleIsReady()
    {
        var q = QueueGraph.Order(new Dictionary<string, string[]> { ["X"] = ["Y"], ["Y"] = ["X"] }, _ => []);
        Assert.True(Assert.Single(q).Ready);
    }
}
