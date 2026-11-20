using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Packet;

/// <summary>What one method (with its folded lambdas) touches: fields, RNG draws, convars.</summary>
/// <c>Reads</c> are instance fields; static field reads (<c>ldsfld</c>) are <c>Statics</c>, so a vector
/// probe can record them as statics rather than node state.
/// <c>Externals</c>: callees outside Assembly-CSharp as <c>Type.Method</c> (the closure drops them;
/// <c>FacepunchBehaviour.Invoke</c> marks an invoke effect).
internal sealed record Facts(SortedSet<string> Reads, SortedSet<string> Writes, SortedDictionary<string, int> Rng, SortedSet<string> Convars, SortedSet<string> Statics, SortedSet<string> Externals);

/// <summary>
/// Field and convar access from IL. RNG draw sites are calls into the types of <see cref="RngTypes"/>
/// (UnityEngine.Random, System.Random, SeedRandom, Unity.Mathematics.Random, Facepunch's helpers).
/// </summary>
internal sealed class MethodFacts
{
    private static readonly string[] RngTypes =
        ["UnityEngine.Random", "System.Random", "SeedRandom", "Unity.Mathematics.Random", "Facepunch.Math.Random", "Core.Random"];

    private readonly LoadedBuild _b;
    /// <summary>Convar member key (<c>Type::member</c>, or the accessor's method key) → convar name.</summary>
    private readonly Dictionary<string, string> _convars = new();

    /// <summary>Every field key seen so far → its definition (for <see cref="FieldFacts"/>).</summary>
    public Dictionary<string, FieldDefinition> Defs { get; } = new(StringComparer.Ordinal);

    public MethodFacts(LoadedBuild b, IEnumerable<ConvarRow> convars)
    {
        _b = b;
        foreach (var c in convars)
        {
            _convars.TryAdd(c.Member, c.Name);
            var sep = c.Member.IndexOf("::", StringComparison.Ordinal);
            if (sep > 0 && c.Kind == "var") _convars.TryAdd(c.Member[..sep] + "::get_" + c.Member[(sep + 2)..], c.Name);
        }
    }

    public Facts Of(MethodDefinition m)
    {
        var f = new Facts(new(StringComparer.Ordinal), new(StringComparer.Ordinal), new(StringComparer.Ordinal), new(StringComparer.Ordinal), new(StringComparer.Ordinal), new(StringComparer.Ordinal));
        foreach (var body in _b.WithFolds(m).Where(x => x.HasBody))
        foreach (var ins in body.Body.Instructions)
        {
            switch (ins.Operand)
            {
                case FieldReference fr:
                    Field(f, fr, ins.OpCode.Code);
                    break;
                case MethodReference mr when ins.OpCode.Code is Code.Call or Code.Callvirt:
                    var type = IlHasher.Normalize(mr.DeclaringType.GetElementType().FullName);
                    if (RngTypes.Contains(type)) Bump(f.Rng, type + "." + mr.Name);
                    var getter = type + "::" + mr.Name;
                    if (_convars.TryGetValue(getter, out var cv)) f.Convars.Add(cv);
                    if (LoadedBuild.TryResolve(mr) is not { } d || d.Module.Assembly.Name.Name != Closure.GameAssembly)
                        f.Externals.Add(type + "." + mr.Name);
                    break;
            }
        }
        return f;
    }

    private void Field(Facts f, FieldReference fr, Code op)
    {
        if (LoadedBuild.TryResolve(fr) is not { } def || def.Module.Assembly.Name.Name != Closure.GameAssembly || def.HasConstant) return;
        if (IlHasher.IsGenerated(def) || IlHasher.IsGenerated(def.DeclaringType)) return;
        var key = IlHasher.Normalize(def.DeclaringType.FullName) + "::" + def.Name;
        Defs.TryAdd(key, def);
        if (_convars.TryGetValue(key, out var cv)) f.Convars.Add(cv);
        switch (op)
        {
            case Code.Ldfld: f.Reads.Add(key); break;
            case Code.Ldsfld: f.Statics.Add(key); break;
            case Code.Stfld or Code.Stsfld: f.Writes.Add(key); break;
            case Code.Ldflda: f.Reads.Add(key); f.Writes.Add(key); break;
            case Code.Ldsflda: f.Statics.Add(key); f.Writes.Add(key); break;
        }
    }

    private static void Bump(SortedDictionary<string, int> d, string k) => d[k] = d.GetValueOrDefault(k) + 1;
}
