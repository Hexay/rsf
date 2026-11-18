using System;
using System.Collections.Generic;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// curves.json: native `AnimationCurve.Evaluate` as an oracle. `climate`: each biome's live
    /// `ClimateParameters.Temperature` keys (with weights and weightedMode) and the curve evaluated
    /// at random hours plus ±3 ulps around every key. `random`: two-key curves with random
    /// tangents, `[t0, v0, in0, out0, t1, v1, in1, out1, t, value]`. Floats are hex bit patterns.
    /// </summary>
    internal static class CurveOracle
    {
        private static string H(float v) => ((uint)BitConverter.SingleToInt32Bits(v)).ToString("x8");
        private static float Ulp(float v, int k) => BitConverter.Int32BitsToSingle(BitConverter.SingleToInt32Bits(v) + k);

        public static void Curves(Out o)
        {
            var root = Out.Obj();
            var rng = new System.Random(26139947);
            var rows = 0;
            var c = SingletonComponent<Climate>.Instance;
            var climate = Out.Obj();
            if (c != null)
                foreach (var (name, p) in new[] { ("Arid", c.Arid), ("Temperate", c.Temperate), ("Tundra", c.Tundra), ("Arctic", c.Arctic), ("Jungle", c.Jungle) })
                {
                    var curve = p.Temperature;
                    var keys = new List<object>();
                    var hours = new List<float>();
                    foreach (var k in curve.keys)
                    {
                        keys.Add(new List<object> { H(k.time), H(k.value), H(k.inTangent), H(k.outTangent), H(k.inWeight), H(k.outWeight), (int)k.weightedMode });
                        for (var u = -3; u <= 3; u++) hours.Add(Ulp(k.time, u));
                    }
                    for (var i = 0; i < 4000; i++) hours.Add((float)(rng.NextDouble() * 24.5));
                    var samples = new List<object>();
                    foreach (var h in hours) samples.Add(new List<object> { H(h), H(curve.Evaluate(h)) });
                    var b = Out.Obj();
                    b["pre"] = (int)curve.preWrapMode;
                    b["post"] = (int)curve.postWrapMode;
                    b["keys"] = keys;
                    b["samples"] = samples;
                    climate[name] = b;
                    rows += samples.Count;
                }
            root["climate"] = climate;
            var random = new List<object>();
            for (var i = 0; i < 3000; i++)
            {
                var t0 = (float)(rng.NextDouble() * 20 - 5);
                var dx = (float)Math.Pow(10, rng.NextDouble() * 4 - 2);
                var k0 = new Keyframe(t0, (float)(rng.NextDouble() * 80 - 40), Tan(rng), Tan(rng));
                var k1 = new Keyframe(t0 + dx, (float)(rng.NextDouble() * 80 - 40), Tan(rng), Tan(rng));
                var curve = new AnimationCurve(k0, k1);
                for (var j = 0; j < 3; j++)
                {
                    var t = k0.time + (float)rng.NextDouble() * (k1.time - k0.time);
                    random.Add(new List<object> { H(k0.time), H(k0.value), H(k0.inTangent), H(k0.outTangent), H(k1.time), H(k1.value), H(k1.inTangent), H(k1.outTangent), H(t), H(curve.Evaluate(t)) });
                }
            }
            root["random"] = random;
            o.Write("curves.json", root, rows + random.Count);
        }

        private static float Tan(System.Random rng) => rng.Next(8) == 0 ? 0f : (float)(rng.NextDouble() * 20 - 10);
    }
}
