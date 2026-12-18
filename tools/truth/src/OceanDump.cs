using System;
using System.Collections.Generic;
using System.Linq;

namespace Rsf.Truth
{
    /// <summary>
    /// ocean.json: <c>WaterSystem.Instance.oceanSettings</c>, the inputs of <c>OceanSimulation</c>'s
    /// CPU heights (`name` names its StreamingAssets `.physicsdata.dat`, which truth-run.sh copies
    /// beside the dump), and `WaterSystem.OceanLevel`. Floats are hex bit patterns.
    /// </summary>
    internal static class OceanDump
    {
        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");

        public static void Ocean(Out o)
        {
            var root = Out.Obj();
            var s = WaterSystem.Instance != null ? WaterSystem.Instance.oceanSettings : null;
            if (s != null)
            {
                root["name"] = s.name;
                root["octaveScales"] = (s.octaveScales ?? new float[0]).Select(H).Cast<object>().ToList();
                root["spectrumRanges"] = (s.spectrumRanges ?? new float[0]).Select(H).Cast<object>().ToList();
                root["beauforts"] = (s.spectrumSettings ?? new Rust.Water5.OceanSpectrumSettings[0]).Select(x => H(x.beaufort)).Cast<object>().ToList();
                root["distanceAttenuationFactor"] = H(s.distanceAttenuationFactor);
                root["depthAttenuationFactor"] = H(s.depthAttenuationFactor);
                root["oceanLevel"] = H(WaterSystem.OceanLevel);
            }
            o.Write("ocean.json", root, s != null ? 1 : 0);
        }
    }
}
