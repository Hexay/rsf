namespace RsfHost;

/// Console and chat lines into Oxide. TODO: build a ConsoleSystem.Arg, call IOnServerCommand, then
/// Index.Server.Dict's Call; chat via IOnPlayerChat with a BasePlayer proxy (plugins-handover.md).
static class Commands
{
    public static bool Console(Caller c)
    {
        if (c.Line.Trim() != "rsf.ping") return false;
        Host.Reply("pong");
        return true;
    }

    public static bool Chat(Caller c) => false;
}
