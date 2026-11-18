using Rsf.Standin;

namespace RsfHost;

/// Routing.cs's later sites (Chat.say, BroadcastPlayerAction, MountPlayer, BaseOven.SVSwitch and
/// get_CanRunWithNoFuel, Cow.TryMilk and MilkedAmount, GrowableEntity's RPCs); slots
/// mirror crates/rsf-server/src/plugins/route_server.rs and route_entity.rs.
static unsafe partial class Routing
{
    /// false = not one of these sites, or no proxy to call it on.
    static bool InvokeMore(RouteAbi* a)
    {
        switch (a->Site.ToString())
        {
            case Sites.Say:
                if (Entities.Find(a->Other) is not BasePlayer talker) return false;
                ConVar.Chat.say(new ConsoleSystem.Arg(ConsoleSystem.Option.Server.FromConnection(talker.Connection), "chat.say " + a->S0.ToString()));
                return true;
            case Sites.PlayerAction or Sites.PlayerAction2:
                if (!Subject(a->Other, out var subjectA)) return false;
                if (a->Site.ToString() == Sites.PlayerAction)
                {
                    ConVar.Chat.BroadcastPlayerAction(subjectA, a->S0.ToString());
                    return true;
                }
                if (!Subject((ulong)a->I[0], out var subjectB)) return false;
                ConVar.Chat.BroadcastPlayerAction(subjectA, a->S0.ToString(), subjectB, a->S1.ToString());
                return true;
            case Sites.MountPlayer:
                if (Entities.Find(a->Ent) is not BaseMountable seat || Entities.Find(a->Other) is not BasePlayer rider) return false;
                seat.MountPlayer(rider);
                return true;
            case Sites.OvenSwitch:
                if (Entities.Find(a->Ent) is not BaseOven oven || Entities.Find(a->Other) is not BasePlayer user) return false;
                oven.SVSwitch(new BaseEntity.RPCMessage { player = user, connection = user.Connection, read = Read((byte)a->I[0]) });
                return true;
            case Sites.TryMilk:
                if (Entities.Find(a->Ent) is not Rust.Ai.Gen2.Cow milked || Entities.Find(a->Other) is not BasePlayer milker) return false;
                milked.TryMilk(milker);
                return true;
            case Sites.MilkedAmount:
                if (Entities.Find(a->Ent) is not Rust.Ai.Gen2.Cow cow) return false;
                reached = cow.MilkedAmount();
                return true;
            case Sites.CanRunWithNoFuel:
                if (Entities.Find(a->Ent) is not BaseOven fuelless) return false;
                reached = fuelless.CanRunWithNoFuel ? 1 : 0;
                return true;
            case Sites.PickFruit or Sites.TakeClone or Sites.RemoveDying:
                return InvokeGrowable(a);
            default:
                return false;
        }
    }

    /// Bridge.Original's slots for these sites; false = not one of them.
    static bool OriginalMore(string site, object instance, object?[] args, ref RouteAbi call, ref string s0, ref string s1)
    {
        switch (site)
        {
            case Sites.Say:
                if (args[0] is not ConsoleSystem.Arg arg || arg.Connection?.player is not BaseNetworkable talker) return false;
                call.Other = talker.net?.ID.Value ?? 0;
                s0 = arg.FullString.ToString();
                return true;
            case Sites.PlayerAction or Sites.PlayerAction2:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                s0 = args[1] as string ?? "";
                if (site == Sites.PlayerAction) return true;
                call.I[0] = (long)((args[2] as BaseNetworkable)?.net?.ID.Value ?? 0);
                s1 = args[3] as string ?? "";
                return true;
            case Sites.MountPlayer:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                return call.Other != 0;
            case Sites.OvenSwitch:
                if (args[0] is not BaseEntity.RPCMessage msg || msg.player?.net == null) return false;
                call.Other = msg.player.net.ID.Value;
                // Vanilla's first statement: `msg.read.Bit()`.
                try { call.I[0] = msg.read?.Bit() == true ? 1 : 0; } catch { }
                return true;
            case Sites.TryMilk:
                call.Other = (args[0] as BaseNetworkable)?.net?.ID.Value ?? 0;
                call.F[0] = (instance as Rust.Ai.Gen2.Cow)?.MilkCooldown ?? 0f;
                return call.Other != 0;
            case Sites.MilkedAmount or Sites.CanRunWithNoFuel:
                return true;
            case Sites.PickFruit or Sites.TakeClone or Sites.RemoveDying or Sites.PickFruitAll or Sites.TakeCloneAll or Sites.RemoveDyingAll:
                call.Other = args[0] is BaseEntity.RPCMessage picked ? picked.player?.net?.ID.Value ?? 0 : 0;
                return call.Other != 0;
            default:
                return false;
        }
    }

    /// The growable gates: the RPC as the client sent it (they read no payload).
    static bool InvokeGrowable(RouteAbi* a)
    {
        if (Entities.Find(a->Ent) is not GrowableEntity plant || Entities.Find(a->Other) is not BasePlayer picker) return false;
        var msg = new BaseEntity.RPCMessage { player = picker, connection = picker.Connection };
        switch (a->Site.ToString())
        {
            case Sites.PickFruit: plant.RPC_PickFruit(msg); return true;
            case Sites.TakeClone: plant.RPC_TakeClone(msg); return true;
            case Sites.RemoveDying: plant.RPC_RemoveDying(msg); return true;
            default: return false;
        }
    }

    /// null subject = "SERVER"; false = an id without a proxy.
    static bool Subject(ulong id, out BasePlayer? p)
    {
        p = id == 0 ? null : Entities.Find(id) as BasePlayer;
        return id == 0 || p != null;
    }

    /// An RPC payload holding one byte, as the client's RPC carried it (null when the stand-in cannot build one).
    static Network.NetRead? Read(byte b)
    {
        try
        {
            var r = new Network.NetRead();
            r.Init(new byte[] { b });
            return r;
        }
        catch { return null; }
    }
}
