using System.Text.RegularExpressions;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>A vanilla method an rsf-unity fn ports: its Rust path and which parameters it takes <c>&amp;mut</c>.</summary>
/// <param name="Types">The Rust parameter types (a <c>&amp;</c> one is lent: <see cref="Translator"/>'s <c>Lend</c>).</param>
internal sealed record UnityFn(string Path, int Arity, bool[] ByRef, string Where, string[]? Types = null);

/// <summary>
/// Unity built-ins → rsf-unity, from rsf-unity's own <c>/// port:</c> tags (the free fn after each tag).
/// A Unity method no tag names is unmapped: the emitter writes <c>todo!</c>, never a std stand-in.
/// Several fns may carry one tag (an `(x, y)` helper and its `Vec2` form): the one whose arity fits wins.
/// </summary>
internal sealed partial class UnityMap
{
    private readonly Dictionary<string, List<UnityFn>> _byKey = new(StringComparer.Ordinal);
    public List<string> Skipped { get; } = new();

    [GeneratedRegex(@"^pub fn (?<name>\w+)(?:<[^>]*>)?\((?<params>[^)]*)\)")]
    private static partial Regex FnLine();

    public UnityMap(BuildIndex index, string repo)
    {
        var resolver = new TagResolver(index);
        foreach (var tag in PortTags.Scan(repo).Where(t => t.File.StartsWith("crates/rsf-unity/src/", StringComparison.Ordinal)))
        {
            var r = resolver.Resolve(tag);
            if (!r.Ok || r.Methods.Count is 0 or > 2) continue;
            var lines = File.ReadAllLines(Path.Combine(repo, tag.File));
            var i = tag.Line;
            while (i < lines.Length && (lines[i].TrimStart().StartsWith("///") || lines[i].TrimStart().StartsWith("#["))) i++;
            var sig = i < lines.Length ? lines[i] : "";
            for (var j = i + 1; j < lines.Length && !sig.Contains(')'); j++) sig += " " + lines[j].Trim();
            var m = FnLine().Match(sig);
            if (!m.Success) { Skipped.Add(tag.Where + " " + tag.Tag); continue; }
            var name = m.Groups["name"].Value;
            if (Accessor(r.Methods, name) is not { } key) continue;
            // a tuple parameter or return ((x, y) pairs) doesn't take the Unity value
            if (m.Groups["params"].Value.Contains('(') || sig[m.Length..].TrimStart().StartsWith("-> (", StringComparison.Ordinal)) { Skipped.Add(tag.Where + " " + tag.Tag); continue; }
            var ps = m.Groups["params"].Value.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            var types = ps.Select(p => p[(p.IndexOf(':') + 1)..].Trim()).ToArray();
            Add(key, new UnityFn(ModulePath(tag.File) + "::" + name, ps.Length, ps.Select(p => p.Contains("&mut")).ToArray(), tag.Where, types));
        }
    }

    /// <summary>
    /// The one method a tag ports. A property tag (<c>Quaternion.eulerAngles (get)</c>) resolves to
    /// both accessors; the fn named <c>set_…</c> ports the setter, and any other fn ports the getter.
    /// </summary>
    private static string? Accessor(List<MethodEntry> ms, string fn)
    {
        if (ms.Count == 1) return ms[0].Key;
        var want = fn.StartsWith("set_", StringComparison.Ordinal) ? "::set_" : "::get_";
        var hit = ms.Where(e => e.Key.Contains(want, StringComparison.Ordinal)).ToList();
        return hit.Count == 1 && ms.All(e => e.Key.Contains("::get_") || e.Key.Contains("::set_")) ? hit[0].Key : null;
    }

    /// <summary>A map from given entries (tests).</summary>
    public UnityMap(IEnumerable<(string Key, UnityFn Fn)> entries)
    {
        foreach (var (k, f) in entries) Add(k, f);
    }

    private void Add(string key, UnityFn f)
    {
        if (!_byKey.TryGetValue(key, out var list)) _byKey[key] = list = new();
        list.Add(f);
    }

    public int Count => _byKey.Count;

    /// <summary>Whether an rsf-unity fn ports the method of index key <paramref name="key"/>.</summary>
    public bool Ports(string key) => _byKey.ContainsKey(key);

    /// <summary>The fn porting <paramref name="m"/> that takes <paramref name="arity"/> parameters (receiver included).</summary>
    public UnityFn? Find(IMethod m, int arity) => _byKey.GetValueOrDefault(Key(m))?.FirstOrDefault(f => f.Arity == arity);

    /// <summary>The index key spelling (Cecil full names) of a decompiler method.</summary>
    public static string Key(IMethod m)
    {
        var def = (IMethod)m.MemberDefinition;
        var ps = string.Join(",", def.Parameters.Select(p => p.Type.ReflectionName.Replace('+', '/')));
        var arity = def.TypeParameters.Count > 0 ? "`" + def.TypeParameters.Count : "";
        return $"{def.DeclaringType.ReflectionName.Replace('+', '/')}::{def.Name}{arity}({ps})";
    }

    private static string ModulePath(string file)
    {
        var rel = file["crates/rsf-unity/src/".Length..^".rs".Length].Split('/').ToList();
        if (rel[^1] is "mod" or "lib") rel.RemoveAt(rel.Count - 1);
        return string.Join("::", rel.Prepend("rsf_unity"));
    }

    /// <summary>Whether <paramref name="t"/> is a Unity built-in the emitter must not dispatch (math the port computes).</summary>
    public static bool IsMathType(IType t) => t.FullName is "UnityEngine.Mathf" or "UnityEngine.Vector3" or "UnityEngine.Quaternion"
        or "UnityEngine.Vector2" or "UnityEngine.Vector4" or "UnityEngine.Matrix4x4" or "System.Math" or "UnityEngine.Color" or "Mathx" or "Vector3Ex" or "UnityEngine.Vector3Ex"
        or "UnityEngine.Ray" or "UnityEngine.Bounds";
}
