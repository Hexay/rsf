namespace Rsre.Packet;

/// <summary>
/// One step of a port queue: a method, or a call cycle ported together. <see cref="Level"/> = longest
/// chain of unported callee groups below it (0 = ready: every callee it waits on is ported);
/// <see cref="Waits"/> = distinct ported callers of any member.
/// </summary>
internal sealed record QueueStep(string[] Members, int Level, int Waits)
{
    public bool Ready => Level == 0;
}

/// <summary>Callee-first order over unported methods (README § queue): cycles collapsed, then leaves first.</summary>
internal static class QueueGraph
{
    /// <param name="edges">method → its unported callees; every callee must itself be a key.</param>
    /// <param name="waiters">method → ported methods that call it.</param>
    /// <returns>Groups in topological order, callees first; among groups whose callees are all
    /// emitted, more waiting ported callers first, then by name.</returns>
    public static List<QueueStep> Order(IReadOnlyDictionary<string, string[]> edges, Func<string, IEnumerable<string>> waiters)
    {
        var groups = Components(edges);
        var groupOf = new Dictionary<string, int>();
        for (var g = 0; g < groups.Count; g++) foreach (var m in groups[g]) groupOf[m] = g;
        var below = groups.Select((ms, g) => ms.SelectMany(m => edges[m]).Select(c => groupOf[c]).Where(c => c != g).ToHashSet()).ToList();

        // Tarjan emits a component after every component it reaches, so levels fill in one pass.
        var level = new int[groups.Count];
        for (var g = 0; g < groups.Count; g++) level[g] = below[g].Count == 0 ? 0 : below[g].Max(c => level[c]) + 1;
        var waits = groups.Select(ms => ms.SelectMany(waiters).Distinct().Count()).ToArray();

        var pending = below.Select(b => b.Count).ToArray();
        var above = groups.Select(_ => new List<int>()).ToArray();
        for (var g = 0; g < groups.Count; g++) foreach (var c in below[g]) above[c].Add(g);
        var open = new PriorityQueue<int, (int, string)>();
        for (var g = 0; g < groups.Count; g++) if (pending[g] == 0) open.Enqueue(g, (-waits[g], groups[g][0]));
        var order = new List<QueueStep>();
        while (open.TryDequeue(out var g, out _))
        {
            order.Add(new QueueStep(groups[g], level[g], waits[g]));
            foreach (var a in above[g]) if (--pending[a] == 0) open.Enqueue(a, (-waits[a], groups[a][0]));
        }
        return order;
    }

    /// <summary>Strongly connected components (Tarjan, iterative), members sorted, callees' components first.</summary>
    private static List<string[]> Components(IReadOnlyDictionary<string, string[]> edges)
    {
        var index = new Dictionary<string, int>();
        var low = new Dictionary<string, int>();
        var onStack = new HashSet<string>();
        var stack = new Stack<string>();
        var result = new List<string[]>();
        foreach (var root in edges.Keys.Order(StringComparer.Ordinal))
        {
            if (index.ContainsKey(root)) continue;
            var work = new Stack<(string Node, int Next)>();
            Visit(root);
            work.Push((root, 0));
            while (work.Count > 0)
            {
                var (v, next) = work.Pop();
                var callees = edges[v];
                if (next < callees.Length)
                {
                    work.Push((v, next + 1));
                    var w = callees[next];
                    if (!index.ContainsKey(w)) { Visit(w); work.Push((w, 0)); }
                    else if (onStack.Contains(w)) low[v] = Math.Min(low[v], index[w]);
                    continue;
                }
                if (work.Count > 0) { var parent = work.Peek().Node; low[parent] = Math.Min(low[parent], low[v]); }
                if (low[v] != index[v]) continue;
                var comp = new List<string>();
                string x;
                do { x = stack.Pop(); onStack.Remove(x); comp.Add(x); } while (x != v);
                result.Add(comp.Order(StringComparer.Ordinal).ToArray());
            }
        }
        return result;

        void Visit(string v)
        {
            index[v] = low[v] = index.Count;
            stack.Push(v);
            onStack.Add(v);
        }
    }
}
