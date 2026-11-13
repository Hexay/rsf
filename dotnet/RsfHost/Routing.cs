using System.Reflection;
using System.Text;
using HarmonyLib;
using Rsf.Standin;

namespace RsfHost;

/// Harmony routing (docs/server/PLUGINS.md § Harmony routing). The server's ports of patched
/// methods call Invoke, which calls the patched stand-in method; its stand-in body (Bridge.Original)
/// hands the arguments back through Host.Original, which runs the port. Slots per site mirror
/// crates/rsf-server/src/plugins/route.rs.
static unsafe class Routing
{
    static HashSet<string> reported = new();

    /// `Type.Method(ParamType,…)`, the key crates/rsf-plugins/src/sites.rs matches.
    public static string Key(MethodBase m) =>
        $"{m.DeclaringType?.Name}.{m.Name}({string.Join(",", m.GetParameters().Select(p => p.ParameterType.Name))})";

    /// Reports patched methods to the server's site bitset (unknown keys are ignored there).
    public static void Refresh()
    {
        var now = Harmony.GetAllPatchedMethods().Select(Key).ToHashSet();
        foreach (var k in now.Where(k => !reported.Contains(k))) Host.HookSubscribed(k, true);
        foreach (var k in reported.Where(k => !now.Contains(k))) Host.HookSubscribed(k, false);
        reported = now;
    }

    /// false = no proxy to call it on (the server runs its port itself).
    public static bool Invoke(RouteAbi* a)
    {
        switch (a->Site.ToString())
        {
            case Sites.Teleport:
                if (Entities.Find(a->Ent) is not BasePlayer p) return false;
                p.Teleport(new UnityEngine.Vector3(a->Vec[0], a->Vec[1], a->Vec[2]));
                return true;
            case Sites.SignalBroadcast:
                if (Entities.Find(a->Ent) is not BaseEntity e) return false;
                var source = a->I[1] == 0 ? null : Players.OfId((ulong)a->I[1]).Connection;
                e.SignalBroadcast((BaseEntity.Signal)a->I[0], a->S0.ToString(), source, a->S1.ToString(), a->F[0]);
                return true;
            default:
                return false;
        }
    }

    /// Bridge.Original: a routed method's stand-in body, with the arguments its prefixes left.
    public static void Original(string site, object instance, object?[] args)
    {
        var call = new RouteAbi();
        string s0 = "", s1 = "";
        call.Ent = (instance as BaseNetworkable)?.net?.ID.Value ?? 0;
        switch (site)
        {
            case Sites.Teleport:
                var v = (UnityEngine.Vector3)args[0]!;
                (call.Vec[0], call.Vec[1], call.Vec[2]) = (v.x, v.y, v.z);
                break;
            case Sites.SignalBroadcast:
                call.I[0] = (int)(BaseEntity.Signal)args[0]!;
                s0 = args[1] as string ?? "";
                call.I[1] = (long)((args[2] as Network.Connection)?.userid ?? 0);
                s1 = args[3] as string ?? "";
                call.F[0] = (float)args[4]!;
                break;
            default:
                return;
        }
        if (call.Ent == 0 || Host.Api.Original == null) return;
        byte[] site8 = Encoding.UTF8.GetBytes(site), b0 = Encoding.UTF8.GetBytes(s0), b1 = Encoding.UTF8.GetBytes(s1);
        fixed (byte* ps = site8, p0 = b0, p1 = b1)
        {
            call.Site = new Str { Ptr = ps, Len = (nuint)site8.Length };
            call.S0 = new Str { Ptr = p0, Len = (nuint)b0.Length };
            call.S1 = new Str { Ptr = p1, Len = (nuint)b1.Length };
            Host.Api.Original(&call);
        }
        // The port may have moved it: postfixes and the write-back see the server's state.
        Entities.Find(call.Ent);
    }
}
