namespace RsfHost;

/// `RSF_PLUGIN_FIRST_CHANCE=1`: logs every exception thrown under a plugin frame on the sim thread, caught
/// or not, with its stack, for plugins that swallow them (BetterLoot's OnServerInitialized). Off by default.
static class FirstChance
{
    [ThreadStatic] static bool inside;
    static int simThread;

    public static void Install()
    {
        if (Environment.GetEnvironmentVariable("RSF_PLUGIN_FIRST_CHANCE") != "1") return;
        simThread = Environment.CurrentManagedThreadId;
        AppDomain.CurrentDomain.FirstChanceException += (_, e) =>
        {
            if (inside || Environment.CurrentManagedThreadId != simThread) return;
            inside = true;
            try
            {
                var stack = new System.Diagnostics.StackTrace(1, false).ToString();
                // NotImpl.Init: a stand-in field initializer that throws by design (PLUGINS.md § Stand-in generation rules).
                if (stack.Contains("Oxide.Plugins.") && !stack.Contains("Rsf.Standin.NotImpl.Init")) Host.Info($"first chance {e.Exception.GetType().Name}: {e.Exception.Message}\n{stack}");
            }
            finally { inside = false; }
        };
    }
}
