using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>
/// LeanTween's static easing functions called directly: `pre.calls` = [{m, a: floats}], one record per call
/// (the result's bits). The overload is the one whose parameters are all floats, as many as `a`. No scene.
/// </summary>
internal sealed class EaseKind : IKind
{
    readonly Dictionary<(string, int), MethodInfo> _methods = typeof(LeanTween).GetMethods(BindingFlags.Static | BindingFlags.Public)
        .Where(m => m.ReturnType == typeof(float) && m.GetParameters().All(p => p.ParameterType == typeof(float)))
        .ToDictionary(m => (m.Name, m.GetParameters().Length));

    public JsonArray Run(JsonElement scenario)
    {
        var pass = new JsonArray();
        foreach (var call in scenario.GetProperty("pre").GetProperty("calls").EnumerateArray())
        {
            object[] a = [.. call.GetProperty("a").EnumerateArray().Select(e => (object)Floats.Decode(e))];
            pass.Add(Hex((float)_methods[(call.GetProperty("m").GetString()!, a.Length)].Invoke(null, a)!));
        }
        return [pass];
    }

    /// Every NaN as one: which operand's sign a NaN born of two NaNs takes is the code generator's choice (UI-PORT.md § Hazards).
    public static string Hex(float v) => float.IsNaN(v) ? "7fc00000" : Floats.Hex(v);
}
