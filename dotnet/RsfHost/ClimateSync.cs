using System.Runtime.InteropServices;
using Rsf.Standin;

namespace RsfHost;

/// crates/rsf-plugins/src/world.rs's WeatherInfo.
[StructLayout(LayoutKind.Sequential)]
public struct WeatherInfo
{
    public float Wind, Rain, Thunder, Rainbow, Fogginess, Coverage;
    public float Blend;
    public uint SeedPrevious, SeedTarget, SeedNext;
    public int PickPrevious, PickTarget, PickNext;
}

public static unsafe partial class Host
{
    public static WeatherInfo? Weather()
    {
        WeatherInfo w;
        return Api.Weather != null && Api.Weather(&w) == 1 ? w : null;
    }
}

/// `SingletonComponent<Climate>.Instance`'s weather. port: Climate.Awake (presets Reset, overrides at
/// -1) with the prefab's WeatherPresets and Weather chances from truth weather.json; before each
/// frame the server's Climate.Update result (`Host.Weather`). Presets carry only the six fields
/// weather.json has; their other Atmosphere/Clouds values stay at Reset's -1.
static class ClimateSync
{
    static WeatherPreset[] presets = [];

    static WeatherPreset Preset()
    {
        var p = (WeatherPreset)Proxy.Create(typeof(WeatherPreset));
        p.Reset();
        return p;
    }

    public static void Boot()
    {
        if (SingletonComponent<Climate>.Instance is not { } c) return;
        c.WeatherState = Preset();
        c.DeepSeaWeatherState = Preset();
        c.WeatherClampsMin = Preset();
        c.WeatherClampsMax = Preset();
        c.WeatherOverrides = Preset();
        c.Overrides = new LegacyWeatherState(c.WeatherOverrides);
        c.Weather = TruthData.Weather;
        presets = TruthData.WeatherPresets.Select(t =>
        {
            var p = Preset();
            p.name = t.Name;
            p.Type = (WeatherPresetType)t.Type;
            Apply(p, t.V[0], t.V[1], t.V[2], t.V[3], t.V[4], t.V[5]);
            return p;
        }).ToArray();
        c.WeatherPresets = presets;
        BeforeFrame();
    }

    static void Apply(WeatherPreset p, float wind, float rain, float thunder, float rainbow, float fog, float coverage)
    {
        (p.Wind, p.Rain, p.Thunder, p.Rainbow) = (wind, rain, thunder, rainbow);
        p.Atmosphere.Fogginess = fog;
        p.Clouds.Coverage = coverage;
    }

    public static void BeforeFrame()
    {
        if (SingletonComponent<Climate>.Instance is not { WeatherState: not null } c || Host.Weather() is not { } w) return;
        Apply(c.WeatherState, w.Wind, w.Rain, w.Thunder, w.Rainbow, w.Fogginess, w.Coverage);
        c.WeatherStateBlend = w.Blend;
        (c.WeatherSeedPrevious, c.WeatherSeedTarget, c.WeatherSeedNext) = (w.SeedPrevious, w.SeedTarget, w.SeedNext);
        WeatherPreset? Pick(int i) => i >= 0 && i < presets.Length ? presets[i] : null;
        (c.WeatherStatePrevious, c.WeatherStateTarget, c.WeatherStateNext) = (Pick(w.PickPrevious), Pick(w.PickTarget), Pick(w.PickNext));
    }
}
