using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// Stencil masks: every pass is one frame, with a default canvas material that has the stencil properties
/// (elsewhere it is null and `StencilMaterial.Add` hands the base back). Records the node rects, then per
/// graphic in component order: its material dirty flag, the SetMaterial calls of the pass, `m_StencilValue`,
/// the material its renderer holds, `hasPopInstruction`, `popMaterialCount` and the pop material. A material
/// is `b` (the default), `n` (none yet) or its stencil id, op, compare, read mask, write mask, color mask
/// and whether UNITY_UI_ALPHACLIP is on.
/// </summary>
internal sealed class MaskKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    static readonly string[] Properties = ["_Stencil", "_StencilOp", "_StencilComp", "_StencilReadMask", "_StencilWriteMask", "_ColorMask"];

    static readonly FieldInfo DefaultUi = typeof(Graphic).GetField("s_DefaultUI", Any)!;

    readonly Dictionary<Graphic, int> _materials = [];

    static Type Type(string name) => name == "Canvas" ? typeof(Canvas) : ControlKind.Type(name);

    public JsonArray Run(JsonElement scenario)
    {
        _materials.Clear();
        ((System.Collections.IList)typeof(StencilMaterial).GetField("m_List", Any)!.GetValue(null)!).Clear();
        DefaultUi.SetValue(null, null);
        try
        {
            var scene = Scene.Build(scenario.GetProperty("pre").GetProperty("nodes"), Type);
            var material = new Material(TmpWorld.New<Shader>());
            foreach (string property in Properties) material.SetFloat(property, 0f);
            Renderers.DefaultMaterial = TmpWorld.Model(material);
            scene.Activate();
            var post = new JsonArray { Pass(scene) };
            foreach (var step in scenario.GetProperty("steps").EnumerateArray())
            {
                UguiKind.Apply(scene, step);
                if (step.TryGetProperty("ops", out var ops))
                {
                    foreach (var op in ops.EnumerateArray()) ControlKind.Op(scene, scene.Components[op[0].GetInt32()][op[1].GetInt32()], op[2].GetString()!, op[3]);
                }
                post.Add(Pass(scene));
            }
            return post;
        }
        finally
        {
            // The static outlives the world its material belongs to.
            DefaultUi.SetValue(null, null);
        }
    }

    static string Describe(NObj? material)
    {
        if (material is null) return "n";
        if (ReferenceEquals(material, Renderers.DefaultMaterial)) return "b";
        var m = (NMaterial)material;
        return string.Join(',', Properties.Select(p => (int)m.Floats[Shader.PropertyToID(p)])) + (m.Keywords.Contains("UNITY_UI_ALPHACLIP") ? ",1" : ",0");
    }

    JsonArray Pass(Scene scene)
    {
        var pass = UguiKind.Pass(scene);
        foreach (var g in scene.Components.SelectMany(list => list).OfType<MaskableGraphic>())
        {
            var render = Renderers.Of(g.canvasRenderer);
            int was = _materials.GetValueOrDefault(g);
            _materials[g] = render.Materials;
            bool dirty = (bool)typeof(Graphic).GetField("m_MaterialDirty", Any)!.GetValue(g)!;
            int stencil = (int)typeof(MaskableGraphic).GetField("m_StencilValue", Any)!.GetValue(g)!;
            pass.Add($"S{(dirty ? 1 : 0)};{render.Materials - was};{stencil};{Describe(render.Material)};{(render.HasPop ? 1 : 0)}{render.PopCount};{Describe(render.Pop)}");
        }
        return pass;
    }
}
