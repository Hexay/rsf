using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// A live hierarchy changing shape: the uGUI and RustLayout trees with sibling moves and re-parenting
/// between frames, and Rust.UI's RustLayoutOrder (`Order` holds node indices, -1 = an empty slot).
/// </summary>
internal static partial class UguiGen
{
    public static JsonObject HierScenario(Rng r, string src)
    {
        var scenario = Scenario(r, src);
        var nodes = scenario["pre"]!["nodes"]!.AsArray();
        var parents = Parents(nodes);
        var steps = new JsonArray();
        for (int n = r.Int(1, 3); n > 0; n--) steps.Add(HierStep(r, nodes, parents));
        scenario["steps"] = steps;
        return scenario;
    }

    public static JsonObject OrderScenario(Rng r, string src)
    {
        var scenario = RustScenario(r, src);
        scenario["fn"] = "RustLayoutOrder.ApplyOrder";
        var nodes = scenario["pre"]!["nodes"]!.AsArray();
        var parents = Parents(nodes);
        var orders = new List<int>();
        for (int i = 0; i < nodes.Count; i++)
        {
            var children = Enumerable.Range(0, nodes.Count).Where(k => parents[k] == i).ToList();
            if (children.Count == 0 || !r.Chance(0.7)) continue;
            var order = new JsonArray();
            for (int k = children.Count - 1; k >= 0; k--)
            {
                int j = r.Int(0, k);
                (children[k], children[j]) = (children[j], children[k]);
                if (r.Chance(0.8)) order.Add(children[k]);
                if (r.Chance(0.1)) order.Add(r.Pick(-1, r.Int(0, nodes.Count - 1)));
            }
            var c = nodes[i]!["c"] as JsonArray ?? [];
            c.Insert(r.Int(0, c.Count), new JsonObject { ["t"] = "RustLayoutOrder", ["f"] = new JsonObject { ["Order"] = order } });
            if (c.Parent is null) nodes[i]!["c"] = c;
            orders.Add(i);
        }
        var steps = new JsonArray();
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            var step = HierStep(r, nodes, parents);
            // Off and on again: the second OnEnable is the one that reaches DoLayout.
            if (orders.Count > 0 && r.Chance(0.6))
            {
                int node = r.Pick(orders.ToArray());
                int component = nodes[node]!["c"]!.AsArray().Select((x, k) => (x, k)).First(x => x.x!["t"]!.GetValue<string>() == "RustLayoutOrder").k;
                if (r.Chance(0.5)) step["enabled"] = new JsonArray(new JsonArray(node, component, 0), new JsonArray(node, component, 1));
                else step["active"] = new JsonArray(new JsonArray(node, 0), new JsonArray(node, 1));
            }
            steps.Add(step);
        }
        scenario["steps"] = steps;
        return scenario;
    }

    static int[] Parents(JsonArray nodes) => nodes.Select(n => n!["p"]!.GetValue<int>()).ToArray();

    /// `parents` follows the moves, so a later step never asks for a cycle.
    static JsonObject HierStep(Rng r, JsonArray nodes, int[] parents)
    {
        var step = Step(r, nodes);
        var sibling = new JsonArray();
        for (int k = r.Pick(0, 1, 1, 2); k > 0 && nodes.Count > 1; k--) sibling.Add(new JsonArray(r.Int(1, nodes.Count - 1), r.Pick(0, 0, 1, 2, 3, 99, -1)));
        if (sibling.Count > 0) step["sibling"] = sibling;
        var parent = new JsonArray();
        for (int k = r.Pick(0, 0, 1, 1, 2); k > 0 && nodes.Count > 1; k--)
        {
            int node = r.Int(1, nodes.Count - 1);
            int to = r.Chance(0.06) ? -1 : r.Int(0, nodes.Count - 1);
            bool cycle = false;
            for (int a = to; a >= 0; a = parents[a]) cycle |= a == node;
            if (cycle) continue;
            parents[node] = to;
            parent.Add(new JsonArray(node, to));
        }
        if (parent.Count > 0) step["parent"] = parent;
        return step;
    }
}
