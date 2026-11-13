using System;
using System.Collections.Generic;
using System.Globalization;

namespace UnityEngine
{
    /// Unity's HTML colour parser: #RGB, #RGBA, #RRGGBB, #RRGGBBAA and its named colours.
    public partial class ColorUtility
    {
        static readonly Dictionary<string, Color32> Named = new(StringComparer.OrdinalIgnoreCase)
        {
            ["red"] = new(255, 0, 0, 255), ["cyan"] = new(0, 255, 255, 255), ["blue"] = new(0, 0, 255, 255),
            ["darkblue"] = new(0, 0, 160, 255), ["lightblue"] = new(173, 216, 230, 255), ["purple"] = new(128, 0, 128, 255),
            ["yellow"] = new(255, 255, 0, 255), ["lime"] = new(0, 255, 0, 255), ["fuchsia"] = new(255, 0, 255, 255),
            ["white"] = new(255, 255, 255, 255), ["silver"] = new(192, 192, 192, 255), ["grey"] = new(128, 128, 128, 255),
            ["black"] = new(0, 0, 0, 255), ["orange"] = new(255, 165, 0, 255), ["brown"] = new(165, 42, 42, 255),
            ["maroon"] = new(128, 0, 0, 255), ["green"] = new(0, 128, 0, 255), ["olive"] = new(128, 128, 0, 255),
            ["navy"] = new(0, 0, 128, 255), ["teal"] = new(0, 128, 128, 255), ["aqua"] = new(0, 255, 255, 255),
            ["magenta"] = new(255, 0, 255, 255),
        };

        public static bool TryParseHtmlString(string htmlString, out Color color)
        {
            color = new Color(1f, 1f, 1f, 1f);
            if (string.IsNullOrEmpty(htmlString)) return false;
            if (htmlString[0] != '#')
            {
                if (!Named.TryGetValue(htmlString, out var n)) return false;
                color = n;
                return true;
            }
            var hex = htmlString.Substring(1);
            if (hex.Length is 3 or 4) hex = string.Concat(Array.ConvertAll(hex.ToCharArray(), c => new string(c, 2)));
            if (hex.Length is not (6 or 8) || !uint.TryParse(hex, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var v)) return false;
            if (hex.Length == 6) v = v << 8 | 0xFF;
            color = new Color32((byte)(v >> 24), (byte)(v >> 16), (byte)(v >> 8), (byte)v);
            return true;
        }

        public static bool TryParseHtmlString(ReadOnlySpan<char> input, out Color color) => TryParseHtmlString(input.ToString(), out color);
    }
}
