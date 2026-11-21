using System;
using System.Globalization;
using System.Text;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// fixed: `Time.fixedTime` at each window marker ({"clock":"fixed","ent":0,"tt","dt"}: dt =
    /// fixedTime bits). Its phase against Time.time is set at boot (measured 1/32 s, not 0), so
    /// a body spawned in a window takes its first FixedUpdate from it (rsf_server
    /// weapons::body_pins::next_fixed_step).
    /// </summary>
    internal static class FixedGridTap
    {
        public static void Mark()
        {
            if (!RandTap.OnMain) return;
            RandTap.Write(new StringBuilder(120).Append("{\"t\":").Append(RandTap.Now())
                .Append(",\"tt\":").Append(((uint)BitConverter.SingleToInt32Bits(Time.time)).ToString(CultureInfo.InvariantCulture))
                .Append(",\"clock\":\"fixed\",\"ent\":0,\"dt\":")
                .Append(((uint)BitConverter.SingleToInt32Bits(Time.fixedTime)).ToString(CultureInfo.InvariantCulture)).Append('}').ToString());
        }
    }
}
