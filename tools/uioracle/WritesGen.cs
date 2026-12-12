using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// Rust.UI style controls over style assets: RustButtons in groups (toggle, sibling unpress, tab panels, gradient
/// backgrounds, text / icon children that auto-size), RustToggle, RustSlider, RustWrapper, RustStyler. Steps are
/// frames with a `dt`: pointer handlers, the controls' own methods and properties, style swaps, enable / active flips.
/// Never set: StyleAsset.Tween (LeanTween), RustSlider.NumberInput (TMP_InputField).
/// </summary>
internal static class WritesGen
{
    static JsonNode F(float v) => Floats.Encode(v);

    static float Channel(Rng r) => r.Pick(0f, 1f, 1f, 0.5f, (float)r.Unit(), (float)r.Unit(), 0.25f, 0.2500005f, 2f);

    /// Four in ten come from a palette of three, a channel sometimes off by less than the approximate compares' tolerance.
    internal static JsonObject Color(Rng r)
    {
        if (!r.Chance(0.4)) return new() { ["r"] = F(Channel(r)), ["g"] = F(Channel(r)), ["b"] = F(Channel(r)), ["a"] = F(r.Chance(0.02) ? float.NaN : Channel(r)) };
        float[] c = r.Pick(new[] { 1f, 1f, 1f, 1f }, new[] { 0.25f, 0.5f, 0.75f, 1f }, new[] { 0f, 0f, 0f, 0.5f });
        if (r.Chance(0.5)) c[r.Int(0, 3)] += r.Pick(5e-7f, -5e-7f, 2e-6f);
        return new() { ["r"] = F(c[0]), ["g"] = F(c[1]), ["b"] = F(c[2]), ["a"] = F(c[3]) };
    }

    static JsonObject Group(Rng r, bool overrides)
    {
        var g = new JsonObject { ["Bg"] = Color(r), ["Fg"] = Color(r), ["Icon"] = Color(r) };
        g["UseGradient"] = r.Chance(0.25);
        if (r.Chance(0.5)) g["GradientDirection"] = r.Int(0, 3);
        if (r.Chance(0.5)) g["BgStart"] = Color(r);
        if (r.Chance(0.5)) g["BgEnd"] = Color(r);
        if (r.Chance(0.5)) g["BgOffset"] = F(r.Pick(0f, 0.5f, 0.5000001f, -1f, 1f, (float)(r.Unit() * 2 - 1)));
        if (!overrides) return g;
        foreach (string name in new[] { "OverrideBg", "OverrideFg", "OverrideIcon" })
            g[name] = !r.Chance(0.3);
        return g;
    }

    static JsonObject Style(Rng r) => new() { ["Normal"] = Group(r, false), ["Hovered"] = Group(r, true), ["Pressed"] = Group(r, true), ["Disabled"] = Group(r, true) };

    static JsonObject Margin(Rng r)
    {
        float V() => r.Pick(0f, 0f, 0f, 0.000001f, 4f, 4.000001f, 8f, -2f, (float)(r.Unit() * 20));
        return new JsonObject { ["x"] = F(V()), ["y"] = F(V()), ["z"] = F(V()), ["w"] = F(V()) };
    }

    sealed class Builder(Rng r, int styles)
    {
        public readonly JsonArray Nodes = [];
        public readonly List<(int Node, int Index, string Type)> Controls = [];
        public readonly List<(int Node, int Index)> Graphics = [];
        public readonly List<(int Node, int Index)> Icons = [];

        public int Add(int parent, params JsonObject[] components)
        {
            var node = new JsonObject { ["p"] = parent, ["c"] = new JsonArray([.. components]) };
            if (r.Chance(0.3)) node["rt"] = new JsonObject { ["sizeDelta"] = Floats.Pair(r.Pick(100f, 160f, 40f, (float)r.Int(0, 300)), r.Pick(100f, 30f, (float)r.Int(0, 80))) };
            if (r.Chance(0.04)) node["active"] = false;
            Nodes.Add(node);
            for (int i = 0; i < components.Length; i++)
            {
                string t = components[i]["t"]!.GetValue<string>();
                if (t is "Image" or "RustText" or "RustIcon") Graphics.Add((Nodes.Count - 1, i));
                if (t == "RustIcon") Icons.Add((Nodes.Count - 1, i));
                if (t.StartsWith("Rust") && t is not ("RustText" or "RustIcon")) Controls.Add((Nodes.Count - 1, i, t));
            }
            return Nodes.Count - 1;
        }

        public JsonObject Image()
        {
            var image = new JsonObject { ["t"] = "Image" };
            if (r.Chance(0.3)) image["f"] = new JsonObject { ["m_Color"] = Color(r) };
            if (r.Chance(0.04)) image["enabled"] = false;
            return image;
        }

        public JsonObject Text(string type = "RustText")
        {
            var f = new JsonObject();
            var text = new JsonObject { ["t"] = type, ["f"] = f, ["text"] = new JsonObject { ["w"] = F(r.Pick(40f, 120f, 0f, (float)r.Int(0, 400))), ["h"] = F(r.Pick(16f, 20f, (float)r.Int(1, 40))), ["s"] = F(r.Pick(0f, 0f, 1.5f, -3f)) } };
            if (type == "RustIcon")
            {
                if (r.Chance(0.6)) f["_icon"] = r.Pick(0, 0, 63041, 62137);
                return text;
            }
            if (r.Chance(0.3)) f["AutoSetWidth"] = true;
            if (r.Chance(0.3)) f["AutoSetHeight"] = true;
            if (r.Chance(0.3)) f["AutoSizeParent"] = true;
            if (r.Chance(0.3)) f["MinWidth"] = F(r.Pick(0f, 30f, 60f, 500f));
            if (r.Chance(0.3)) f["MaxWidth"] = F(r.Pick(80f, 100f, 10f, float.PositiveInfinity));
            if (r.Chance(0.3)) f["MinHeight"] = F(r.Pick(0f, 18f, 50f));
            if (r.Chance(0.3)) f["MaxHeight"] = F(r.Pick(20f, 60f, 5f, float.PositiveInfinity));
            return text;
        }

        public JsonObject Control(string type, JsonObject f)
        {
            if (!r.Chance(0.06)) f["_styles"] = r.Int(0, styles - 1);
            f["_useCustomStyle"] = false;
            if (r.Chance(0.15))
            {
                f["_useCustomStyle"] = true;
                f["_embeddedNormal"] = Group(r, false);
                foreach (string name in new[] { "_embeddedHovered", "_embeddedPressed", "_embeddedDisabled" })
                    if (r.Chance(0.7)) f[name] = Group(r, true);
            }
            if (r.Chance(0.15)) f["CurrentState"] = r.Pick(1, 2, 4, 8, 16, 20, 31, 0);
            var control = new JsonObject { ["t"] = type, ["f"] = f };
            if (r.Chance(0.05)) control["enabled"] = false;
            return control;
        }

        /// A component reference to a new child carrying it, or none.
        public JsonNode Child(int parent, JsonObject component, double chance = 1.0) => r.Chance(chance) ? new JsonArray(Add(parent, component), 0) : -1;

        public void Button(int holder, int panel, string name)
        {
            var f = new JsonObject();
            bool own = r.Chance(0.6);
            var gradient = new JsonObject { ["t"] = "UIGradient" };
            if (r.Chance(0.4)) gradient["enabled"] = false;
            if (r.Chance(0.5)) gradient["f"] = new JsonObject { ["m_Color1"] = Color(r), ["m_Color2"] = Color(r), ["m_Offset1"] = F(r.Pick(0f, 0.5f, -0.25f)), ["m_Direction"] = r.Int(0, 3) };
            bool hasGradient = r.Chance(0.25);
            int node = own ? (hasGradient ? Add(holder, Image(), Control("RustButton", f), gradient) : Add(holder, Image(), Control("RustButton", f))) : Add(holder, Control("RustButton", f));
            Nodes[node]!["name"] = name;
            if (own) f["Background"] = new JsonArray(node, 0);
            else if (r.Chance(0.85)) f["Background"] = new JsonArray(hasGradient ? Add(node, Image(), gradient) : Add(node, Image()), 0);
            f["Text"] = Child(node, Text(), 0.85);
            f["SubText"] = Child(node, Text(), 0.3);
            f["Icon"] = Child(node, Text("RustIcon"), 0.4);
            f["IconImage"] = Child(node, Image(), 0.2);
            f["IsToggle"] = r.Chance(0.4);
            f["UnpressSiblings"] = r.Chance(0.35);
            f["PreventToggleOff"] = r.Chance(0.3);
            if (panel >= 0 && r.Chance(0.7)) f["TabPanelTarget"] = panel;
            if (r.Chance(0.5)) f["TextMargin"] = Margin(r);
            if (r.Chance(0.5)) f["TextMarginNoIcon"] = Margin(r);
        }

        public void Toggle(int holder)
        {
            var f = new JsonObject { ["StyleOff"] = r.Chance(0.92) ? r.Int(0, styles - 1) : -1 };
            int node = Add(holder, Image(), Control("RustToggle", f));
            f["Handle"] = Child(node, Image());
            f["TextOn"] = Child(node, Text());
            f["TextOff"] = Child(node, Text());
            foreach (string text in new[] { "TextOn", "TextOff" })
                if (r.Chance(0.4)) Nodes[f[text]![0]!.GetValue<int>()]!["rt"] = new JsonObject { ["anchorMin"] = Floats.Pair(r.Pick(0f, 0.5f), r.Pick(0f, 0.25f, 0.1f)), ["anchorMax"] = Floats.Pair(1f, r.Pick(1f, 0.75f)) };
            if (r.Chance(0.6)) f["TextAlphaWhenDisabled"] = F(r.Pick(0f, 0.5f, 0.3f, 1f, (float)r.Unit()));
            f["Value"] = r.Chance(0.5);
            if (r.Chance(0.4)) f["SliderWidth"] = F(r.Pick(0.3f, 0.5f, 0f, 1f, (float)r.Unit()));
        }

        public void Slider(int holder)
        {
            var f = new JsonObject();
            int node = r.Chance(0.7) ? Add(holder, Image(), Control("RustSlider", f)) : Add(holder, Control("RustSlider", f));
            f["SliderCanvas"] = Child(node, Image());
            if (r.Chance(0.7)) f["MinValue"] = F(r.Pick(0f, 0f, -10f, 5f, (float)(r.Unit() * 10)));
            f["MaxValue"] = F(r.Pick(1f, 1f, 100f, 10f, 0f, 5f, (float)(r.Unit() * 100)));
            f["Integer"] = r.Chance(0.3);
            if (r.Chance(0.5)) f["ValueInternal"] = F(r.Pick(0f, 0.5f, 3f, 7.5f, -1f, (float)(r.Unit() * 20)));
        }

        public void Wrapper(int holder)
        {
            var f = new JsonObject();
            int node = r.Chance(0.7) ? Add(holder, Image(), Control("RustWrapper", f)) : Add(holder, Control("RustWrapper", f));
            f["Text"] = Child(node, Text(), 0.7);
        }

        public void Styler(int holder)
        {
            JsonArray Some()
            {
                var list = new JsonArray();
                for (int n = r.Int(0, 3); n > 0 && Graphics.Count > 0; n--)
                {
                    var g = r.Pick(Graphics.ToArray());
                    list.Add(r.Chance(0.9) ? new JsonArray(g.Node, g.Index) : -1);
                }
                return list;
            }
            var f = new JsonObject { ["_styles"] = r.Chance(0.9) ? r.Int(0, styles - 1) : -1, ["_group"] = r.Int(0, 3), ["Foreground"] = Some(), ["Background"] = Some(), ["Icon"] = Some() };
            Add(holder, new JsonObject { ["t"] = "RustStyler", ["f"] = f });
        }
    }

    public static JsonObject Scenario(Rng r, string src)
    {
        var styles = new JsonArray();
        for (int n = r.Int(2, 4); n > 0; n--) styles.Add(Style(r));
        var b = new Builder(r, styles.Count);
        int root = b.Add(-1, new JsonObject { ["t"] = "Canvas" });
        b.Nodes[root]!.AsObject().Remove("active");
        for (int n = r.Int(1, 3); n > 0; n--)
        {
            switch (r.Int(0, 9))
            {
                case < 4:
                    int holder = b.Add(root);
                    int count = r.Int(1, 3);
                    int panel = -1;
                    if (r.Chance(0.5))
                    {
                        panel = b.Add(root);
                        for (int i = 0; i < count; i++)
                        {
                            if (!r.Chance(0.8)) continue;
                            int page = b.Add(panel);
                            b.Nodes[page]!["name"] = "b" + i;
                            if (r.Chance(0.5)) b.Nodes[page]!["active"] = false;
                        }
                    }
                    for (int i = 0; i < count; i++) b.Button(holder, panel, "b" + i);
                    break;
                case < 6: b.Toggle(root); break;
                case < 8: b.Slider(root); break;
                case 8: b.Wrapper(root); break;
                default: b.Styler(root); break;
            }
        }
        var pre = new JsonObject { ["styles"] = styles, ["nodes"] = b.Nodes, ["dt"] = WritesOps.Dt(r) };
        var steps = new JsonArray();
        for (int n = r.Int(2, 8); n > 0; n--) steps.Add(WritesOps.Step(r, b.Nodes, b.Controls, b.Graphics, b.Icons, styles.Count));
        return new JsonObject { ["fn"] = "RustControl.ApplyStyles", ["src"] = src, ["pre"] = pre, ["steps"] = steps };
    }
}
