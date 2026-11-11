using System;
using System.Collections.Generic;
using System.Globalization;
using System.Reflection;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// tod.json: what the server's sun depends on — `TOD_Sky.World` (latitude, longitude, UTC), the
    /// dome transform the sun hangs under — and an oracle table: `UpdateCelestials` run for a grid
    /// of dates and hours, with SunZenith, SunAzimuth, LerpValue, IsNight and the sun's world
    /// position (`Components.Sun.transform.position`, GrowableEntity.SunRaycast's target). Floats are
    /// hex bit patterns. The cycle is restored afterwards.
    /// </summary>
    internal static class TodDump
    {
        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        private static List<object> V(Vector3 v) => new List<object> { H(v.x), H(v.y), H(v.z) };

        public static void Tod(Out o)
        {
            var sky = TOD_Sky.Instance;
            if (sky == null) { o.Write("tod.json", Out.Obj(), 0); return; }
            var root = Out.Obj();
            root["latitude"] = H(sky.World.Latitude);
            root["longitude"] = H(sky.World.Longitude);
            root["utc"] = H(sky.World.UTC);
            var dome = sky.Components.DomeTransform;
            root["domePosition"] = V(dome.position);
            var q = dome.rotation;
            root["domeRotation"] = new List<object> { H(q.x), H(q.y), H(q.z), H(q.w) };
            root["domeScale"] = V(dome.lossyScale);
            var update = typeof(TOD_Sky).GetMethod("UpdateCelestials", BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public);
            var c = sky.Cycle;
            var (y0, m0, d0, h0) = (c.Year, c.Month, c.Day, c.Hour);
            var rows = new List<object>();
            foreach (var (y, m, d) in new[] { (2024, 1, 15), (2024, 6, 21), (2025, 10, 3) })
                for (var i = 0; i < 96; i++)
                {
                    c.Year = y; c.Month = m; c.Day = d;
                    c.Hour = i * 0.25f + 0.1f;
                    update?.Invoke(sky, null);
                    var r = Out.Obj();
                    r["date"] = string.Format(CultureInfo.InvariantCulture, "{0}-{1}-{2}", y, m, d);
                    r["hour"] = H(c.Hour);
                    r["zenith"] = H(sky.SunZenith);
                    r["azimuth"] = H(sky.SunAzimuth);
                    r["lerp"] = H(sky.LerpValue);
                    r["isNight"] = sky.LerpValue <= 0.1f;
                    r["sun"] = V(sky.Components.Sun.transform.position);
                    rows.Add(r);
                }
            c.Year = y0; c.Month = m0; c.Day = d0; c.Hour = h0;
            update?.Invoke(sky, null);
            root["samples"] = rows;
            o.Write("tod.json", root, rows.Count);
        }
    }
}
