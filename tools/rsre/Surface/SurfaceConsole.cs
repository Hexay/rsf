using Mono.Cecil;
using Mono.Cecil.Cil;

namespace Rsre.Surface;

/// <summary>
/// Console commands and vars a client connection may run: <c>ConsoleGen.All</c>'s entries with
/// <c>ServerUser</c> (anyone) or <c>ServerAdmin</c> (admins), minus <c>RconOnly</c>
/// (<c>ConsoleSystem.Arg.HasPermission</c>), with the <c>arg.GetX(i)</c> calls their bodies make.
/// </summary>
internal static class SurfaceConsole
{
    private const string Command = "ConsoleSystem/Command";
    private const string ArgType = "ConsoleSystem/Arg";
    private const string ArgEx = "UnityEngine.ArgEx";
    private const int HelperDepth = 3;

    private static readonly Dictionary<string, string> Types = new()
    {
        ["GetString"] = "string", ["GetStringView"] = "string", ["GetInt"] = "int", ["GetUInt"] = "uint",
        ["GetULong"] = "ulong", ["GetUInt64"] = "ulong", ["GetLong"] = "long", ["GetFloat"] = "float",
        ["GetBool"] = "bool", ["GetVector3"] = "vector3", ["GetColor"] = "color", ["GetTimestamp"] = "timestamp",
        ["GetTicks"] = "ticks", ["GetPlayer"] = "player", ["GetSleeper"] = "player", ["GetPlayerOrSleeper"] = "player",
        ["GetPlayerOrSleeperOrBot"] = "player", ["GetEntityID"] = "entityid", ["GetItemID"] = "itemid",
    };

    private static readonly Dictionary<string, string> VarTypes = new()
    {
        ["System.Int32"] = "int", ["System.UInt32"] = "uint", ["System.Int64"] = "long", ["System.UInt64"] = "ulong",
        ["System.Single"] = "float", ["System.Double"] = "float", ["System.Boolean"] = "bool", ["System.String"] = "string",
        ["UnityEngine.Vector3"] = "vector3",
    };

    public static List<ConsoleEntry> All(LoadedBuild b)
    {
        var cctor = b.Types.First(t => t.FullName == "ConsoleGen").Methods.First(m => m.Name == ".cctor");
        var rows = new List<ConsoleEntry>();
        var shortNames = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var c in Entries(cctor.Body))
        {
            if (!(c.Flag("ServerAdmin") || c.Flag("ServerUser")) || c.Str("FullName") is not { } name) continue;
            // Index.Initialize: the first server command with a short name owns it in GlobalDict (`noclip` → `debug.noclip`).
            var global = c.Str("Parent") != "global" && c.Str("Name") is { } shortName && shortNames.Add(shortName) ? true : (bool?)null;
            if (c.Flag("RconOnly")) continue;
            var admin = !c.Flag("ServerUser");
            if (c.Flag("Variable"))
                rows.Add(new ConsoleEntry(name, admin, true, new List<string> { VarType(c.Delegates.GetValueOrDefault("SetOveride")) }, null, null, global));
            else if (c.Delegates.GetValueOrDefault("Call") is { } call)
            {
                var (args, dynamic, impl) = Args(b, call);
                rows.Add(new ConsoleEntry(name, admin, false, args, dynamic ? true : null, impl, global));
            }
        }
        return rows.OrderBy(r => r.Name, StringComparer.Ordinal).ToList();
    }

    private sealed class Entry
    {
        public readonly Dictionary<string, object?> Fields = new();
        public readonly Dictionary<string, MethodDefinition> Delegates = new();
        public bool Flag(string f) => Fields.GetValueOrDefault(f) is int i && i != 0;
        public string? Str(string f) => Fields.GetValueOrDefault(f) as string;
    }

    /// <summary>Object initializers in the array ConsoleGen.All is built from: stfld after a constant or a delegate.</summary>
    private static List<Entry> Entries(MethodBody body)
    {
        var entries = new List<Entry>();
        MethodDefinition? ftn = null;
        foreach (var i in body.Instructions)
        {
            if (i.OpCode.Code == Code.Newobj && i.Operand is MethodReference ctor && Xref.Name(ctor.DeclaringType) == Command)
                entries.Add(new Entry());
            else if (i.OpCode.Code is Code.Ldftn && i.Operand is MethodReference f) ftn = LoadedBuild.TryResolve(f);
            else if (i.OpCode.Code == Code.Stfld && i.Operand is FieldReference fr && Xref.Name(fr.DeclaringType) == Command && entries.Count > 0)
            {
                if (fr.FieldType.Name.StartsWith("Action", StringComparison.Ordinal) || fr.FieldType.Name.StartsWith("Func", StringComparison.Ordinal))
                {
                    if (ftn != null) entries[^1].Delegates[fr.Name] = ftn;
                    ftn = null;
                }
                else entries[^1].Fields[fr.Name] = Constant(i.Previous);
            }
        }
        return entries;
    }

    private static object? Constant(Instruction? i) => i?.OpCode.Code switch
    {
        Code.Ldstr => i.Operand,
        >= Code.Ldc_I4_0 and <= Code.Ldc_I4_8 => i.OpCode.Code - Code.Ldc_I4_0,
        Code.Ldc_I4_S => (int)(sbyte)i.Operand,
        Code.Ldc_I4 => i.Operand,
        _ => null,
    };

    /// <summary>The type of what <c>SetOveride</c> stores (the var's own field or property).</summary>
    private static string VarType(MethodDefinition? set)
    {
        var stored = set?.Body.Instructions.Reverse().Select(i => i.Operand switch
        {
            FieldReference f when i.OpCode.Code is Code.Stsfld or Code.Stfld => f.FieldType,
            MethodReference m when m.Name.StartsWith("set_", StringComparison.Ordinal) && m.Parameters.Count == 1 => m.Parameters[0].ParameterType,
            _ => null,
        }).FirstOrDefault(t => t != null);
        return stored is null ? "string" : VarTypes.GetValueOrDefault(stored.FullName, stored.Resolve()?.IsEnum == true ? "int" : "string");
    }

    /// <summary>Positional argument types, whether any index or getter is unknown, and the implementing method.</summary>
    private static (List<string> Args, bool Dynamic, string? Impl) Args(LoadedBuild b, MethodDefinition call)
    {
        var byIndex = new SortedDictionary<int, string>();
        var dynamic = false;
        MethodDefinition? impl = null;
        void Walk(MethodDefinition m, int depth, HashSet<MethodDefinition> seen)
        {
            if (!m.HasBody || !seen.Add(m)) return;
            foreach (var i in m.Body.Instructions)
            {
                if (i.Operand is FieldReference { Name: "Args" } fa && Xref.Name(fa.DeclaringType) == ArgType) dynamic = true;
                if (i.OpCode.Code is not (Code.Call or Code.Callvirt) || i.Operand is not MethodReference r) continue;
                var owner = Xref.Name(r.DeclaringType);
                if (owner is ArgType or ArgEx)
                {
                    if (r.Name is "get_FullString" or "GetPlayerArgs") dynamic = true;
                    if (!r.Name.StartsWith("Get", StringComparison.Ordinal) || !Types.TryGetValue(r.Name, out var type)) continue;
                    var at = StackArgs.Pusher(i, 1);
                    if (Constant(at) is int idx) byIndex.TryAdd(idx, type);
                    else dynamic = true;
                    continue;
                }
                if (!r.Parameters.Any(p => Xref.Name(p.ParameterType) == ArgType) || LoadedBuild.TryResolve(r) is not { } def) continue;
                if (depth == 0 && impl == null) impl = def;
                if (depth < HelperDepth) Walk(def, depth + 1, seen);
                else dynamic = true;
            }
        }
        Walk(call, 0, new HashSet<MethodDefinition>());
        var args = byIndex.Count == 0 ? new List<string>()
            : Enumerable.Range(0, byIndex.Keys.Max() + 1).Select(n => byIndex.GetValueOrDefault(n, "?")).ToList();
        var owner = impl ?? (IlHasher.IsGenerated(call) ? null : call);
        return (args, dynamic, owner is null ? null : b.KeyOf(owner));
    }
}
