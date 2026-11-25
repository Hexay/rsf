using System.Text.RegularExpressions;
using ICSharpCode.Decompiler.TypeSystem;

namespace Rsre.Emit;

/// <summary>A vanilla method an rsf-unity fn ports: its Rust path and which parameters it takes <c>&amp;mut</c>.</summary>
internal sealed record UnityFn(string Path, int Arity, bool[] ByRef, string Where);

/// <summary>
/// Unity built-ins → rsf-unity, from rsf-unity's own <c>/// port:</c> tags (the free fn after each tag).
/// A Unity method no tag names is unmapped: the emitter writes <c>todo!</c>, never a std stand-in.
/// </summary>
internal sealed partial class UnityMap
{
    private readonly Dictionary<string, UnityFn> _byKey = new(StringComparer.Ordinal);
    public List<string> Skipped { get; } = new();

    [GeneratedRegex(@"^pub fn (?<name>\w+)(?:<[^>]*>)?\((?<params>[^)]*)\)")]
    private static partial Regex FnLine();

    public UnityMap(BuildIndex index, string repo)
    {
        var resolver = new TagResolver(index);
        var crateDir = Path.Combine(repo, "crates", "rsf-unity", "src");
        foreach (var tag in PortTags.Scan(repo).Where(t => t.File.StartsWith("crates/rsf-unity/src/", StringComparison.Ordinal)))
        {
            var r = resolver.Resolve(tag);
            if (!r.Ok || r.Methods.Count != 1) continue;
            var lines = File.ReadAllLines(Path.Combine(repo, tag.File));
            var i = tag.Line;
            while (i < lines.Length && (lines[i].TrimStart().StartsWith("///") || lines[i].TrimStart().StartsWith("#["))) i++;
            var sig = i < lines.Length ? lines[i] : "";
            for (var j = i + 1; j < lines.Length && !sig.Contains(')') ; j++) sig += " " + lines[j].Trim();
            var m = FnLine().Match(sig);
            if (!m.Success) { Skipped.Add(tag.Where + " " + tag.Tag); continue; }
            var ps = m.Groups["params"].Value.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            var byRef = ps.Select(p => p.Contains("&mut")).ToArray();
            _byKey.TryAdd(r.Methods[0].Key, new UnityFn(ModulePath(tag.File) + "::" + m.Groups["name"].Value, ps.Length, byRef, tag.Where));
        }
    }

    public int Count => _byKey.Count;

    public UnityFn? Find(IMethod m) => _byKey.GetValueOrDefault(Key(m));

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
        or "UnityEngine.Vector2" or "UnityEngine.Vector4" or "UnityEngine.Matrix4x4" or "System.Math" or "UnityEngine.Color" or "Mathx" or "Vector3Ex";
}
