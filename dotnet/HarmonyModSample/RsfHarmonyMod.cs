using HarmonyLib;

public class RsfHarmonyMod : IHarmonyModHooks
{
    public static int Loaded;

    public void OnLoaded(OnHarmonyModLoadedArgs args) => Loaded++;
    public void OnUnloaded(OnHarmonyModUnloadedArgs args) => Loaded--;
}

[HarmonyPatch(typeof(BasePlayer), nameof(BasePlayer.CanSuicide))]
static class NoSuicide
{
    static bool Prefix(ref bool __result)
    {
        __result = false;
        return false;
    }
}
