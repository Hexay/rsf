using System.Text.Json;
using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Modscan;

public sealed record HookInfo(string Name, string Category, List<string> Sites);

/// Oxide hook names: Rust.opj patch sites plus hooks Oxide's own DLLs raise (Init, Loaded, OnServerInitialized…).
public sealed class HookCatalog
{
    public Dictionary<string, HookInfo> Hooks { get; } = new(StringComparer.Ordinal);
    /// Members Oxide's patcher makes public ("Type::member") or adds (fields such as BasePlayer::IPlayer).
    public HashSet<string> Publicized { get; } = new(StringComparer.Ordinal);
    public HashSet<string> AddedFields { get; } = new(StringComparer.Ordinal);

    public static HookCatalog Load(string opjPath, string oxideDir)
    {
        var cat = new HookCatalog();
        using var doc = JsonDocument.Parse(File.ReadAllBytes(opjPath));
        foreach (var manifest in doc.RootElement.GetProperty("Manifests").EnumerateArray())
        {
            foreach (var h in manifest.GetProperty("Hooks").EnumerateArray())
            {
                var hook = h.GetProperty("Hook");
                string name = hook.GetProperty("HookName").GetString()!;
                string site = $"{Norm(hook.GetProperty("TypeName").GetString()!)}::{hook.GetProperty("Signature").GetProperty("Name").GetString()}";
                string category = hook.TryGetProperty("HookCategory", out var c) ? c.GetString() ?? "" : "";
                cat.Add(name, category, site);
            }
            foreach (var m in manifest.GetProperty("Modifiers").EnumerateArray())
                cat.Publicized.Add(Norm(m.GetProperty("Name").GetString()!));
            foreach (var f in manifest.GetProperty("Fields").EnumerateArray())
                cat.AddedFields.Add($"{Norm(f.GetProperty("TypeName").GetString()!)}::{f.GetProperty("Name").GetString()}");
        }
        foreach (var dll in new[] { "Oxide.Core.dll", "Oxide.CSharp.dll", "Oxide.Rust.dll", "Oxide.Unity.dll" })
            cat.ScanOxideCalls(Path.Combine(oxideDir, dll));
        // Raised through indirections ScanOxideCalls doesn't follow (Plugin.HandleAddedToManager, CSharpPlugin load).
        foreach (var h in new[] { "Init", "Loaded", "OnFrame" }) cat.Add(h, "Oxide", null);
        return cat;
    }

    static string Norm(string t) => t.Replace('/', '.');

    void Add(string name, string category, string? site)
    {
        if (!Hooks.TryGetValue(name, out var info))
            Hooks[name] = info = new HookInfo(name, category, []);
        if (site != null && !info.Sites.Contains(site)) info.Sites.Add(site);
    }

    /// ldstr "X" shortly before a call to Call*Hook* in Oxide's own code → hook "X" raised by the framework.
    void ScanOxideCalls(string path)
    {
        if (!File.Exists(path)) return;
        using var asm = AssemblyDefinition.ReadAssembly(path);
        foreach (var type in asm.MainModule.GetTypes())
        foreach (var method in type.Methods.Where(m => m.HasBody))
        {
            var ins = method.Body.Instructions;
            for (int i = 0; i < ins.Count; i++)
            {
                if (ins[i].OpCode.Code is not (Code.Call or Code.Callvirt) || ins[i].Operand is not MethodReference mr) continue;
                if (!mr.Name.StartsWith("Call") || !mr.Name.Contains("Hook")) continue;
                for (int j = i - 1; j >= Math.Max(0, i - 12); j--)
                {
                    if (ins[j].OpCode.Code != Code.Ldstr) continue;
                    string s = (string)ins[j].Operand;
                    if (s.Length > 2 && char.IsUpper(s[0]) && s.All(char.IsLetterOrDigit))
                        Add(s, Hooks.TryGetValue(s, out var h) ? h.Category : "Oxide", null);
                    break;
                }
            }
        }
    }
}
