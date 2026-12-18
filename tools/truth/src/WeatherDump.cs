using System;
using System.Collections.Generic;

namespace Rsf.Truth
{
    /// <summary>
    /// weather.json: <c>Climate.WeatherPresets</c> in list order (the order
    /// <c>Climate.GetWeatherPreset</c> filters and indexes) with the fields the server's
    /// Climate getters read through <c>WeatherState</c> (Fade + Override), and the
    /// <c>Climate.Weather</c> chances. Floats are hex bit patterns.
    /// </summary>
    internal static class WeatherDump
    {
        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        public static void Weather(Out o)
        {
            var c = SingletonComponent<Climate>.Instance;
            var root = Out.Obj();
            var list = new List<object>();
            if (c != null)
            {
                var w = c.Weather;
                root["chances"] = new List<object> { H(w.ClearChance), H(w.DustChance), H(w.FogChance), H(w.OvercastChance), H(w.StormChance), H(w.RainChance) };
                foreach (var p in c.WeatherPresets)
                {
                    var d = Out.Obj();
                    d["name"] = p == null ? null : p.name;
                    if (p != null)
                    {
                        d["type"] = (int)p.Type;
                        d["wind"] = H(p.Wind);
                        d["rain"] = H(p.Rain);
                        d["thunder"] = H(p.Thunder);
                        d["rainbow"] = H(p.Rainbow);
                        d["fogginess"] = H(p.Atmosphere.Fogginess);
                        d["coverage"] = H(p.Clouds.Coverage);
                        d["ocean"] = H(p.OceanScale);
                    }
                    list.Add(d);
                }
            }
            root["presets"] = list;
            o.Write("weather.json", root, list.Count);
        }
    }
}
