using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Generator weight for what the broad uGUI / RustLayout streams reach too rarely to pin a mutation
/// (docs/client/UI-PORT.md § Gate): a constrained grid holding more children than its constraint count,
/// and a RustLayout resizing its cross axis around fractional child sizes with uneven padding.
/// </summary>
internal static partial class UguiGen
{
    public static JsonObject GridScenario(Rng r, string src)
    {
        var grid = Grid(r);
        var f = grid["f"]!;
        f["m_Constraint"] = r.Pick(1, 2, 1, 2, 0);
        f["m_ConstraintCount"] = r.Pick(r.Int(1, 9), r.Int(5, 9));
        var c = new JsonArray { grid };
        if (r.Chance(0.2)) c.Add(Fitter(r));
        var nodes = new JsonArray { new JsonObject { ["p"] = -1, ["rt"] = new JsonObject { ["sizeDelta"] = RootSize(r) }, ["c"] = c } };
        for (int n = r.Pick(r.Int(2, MaxNodes - 1), r.Int(7, MaxNodes - 1)); n > 0; n--)
        {
            var child = new JsonObject { ["p"] = 0, ["rt"] = ChildRect(r) };
            if (r.Chance(0.1)) child["c"] = new JsonArray { Element(r) };
            if (r.Chance(0.04)) child["active"] = false;
            nodes.Add(child);
        }
        var steps = new JsonArray();
        for (int n = r.Pick(0, 0, 1); n > 0; n--) steps.Add(Step(r, nodes));
        return new JsonObject { ["fn"] = "LayoutRebuilder.Rebuild", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }

    public static JsonObject RustPadScenario(Rng r, string src)
    {
        var layout = RustLayout(r);
        var f = layout["f"]!;
        // Pads of either sign next to fractional sizes: a sum that crosses a binade and comes back keeps the rounding.
        f["Padding"] = new JsonObject { ["left"] = r.Int(-150, 150), ["right"] = r.Int(-150, 150), ["top"] = r.Int(-150, 150), ["bottom"] = r.Int(-150, 150) };
        f["ChildrenFill"] = r.Chance(0.3);
        f["ResizeToChildren"] = r.Chance(0.7);
        f["ResizeToChildrenOpposite"] = r.Chance(0.85);
        f["Spacing"] = Floats.Encode(r.Pick(0f, (float)(r.Unit() * 20), -(float)(r.Unit() * 5)));
        var root = Floats.Pair((float)(r.Unit() * 300), (float)(r.Unit() * 300));
        var nodes = new JsonArray { new JsonObject { ["p"] = -1, ["rt"] = new JsonObject { ["sizeDelta"] = root }, ["c"] = new JsonArray { layout } } };
        for (int n = r.Int(1, 5); n > 0; n--)
        {
            var size = Floats.Pair((float)(r.Unit() * 300), (float)(r.Unit() * 300));
            var child = new JsonObject { ["p"] = 0, ["rt"] = new JsonObject { ["sizeDelta"] = size } };
            if (r.Chance(0.05)) child["active"] = false;
            nodes.Add(child);
        }
        var steps = new JsonArray();
        for (int n = r.Pick(0, 1, 1); n > 0; n--)
        {
            int node = r.Int(1, nodes.Count - 1);
            var rect = new JsonObject { ["sizeDelta"] = Floats.Pair((float)(r.Unit() * 300), (float)(r.Unit() * 300)) };
            steps.Add(new JsonObject { ["rt"] = new JsonArray { new JsonArray(node, rect) }, ["dirty"] = new JsonArray { 0 } });
        }
        return new JsonObject { ["fn"] = "RustLayout.DoLayout", ["src"] = src, ["pre"] = new JsonObject { ["nodes"] = nodes }, ["steps"] = steps };
    }
}
