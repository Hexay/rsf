using System;
using System.Globalization;
using System.Linq;

namespace UnityEngine
{
    /// The string helpers plugins and Oxide.Rust call; same results as rsf-server's ports
    /// (escape_rich_text: crates/rsf-server/src/conn/chat.rs).
    public static partial class StringEx
    {
        public static string EscapeRichText(this string str, bool altMode = false) =>
            str?.Replace("<", "<​").Replace(">", "​>").Replace("\\", "\\​");

        public static bool Contains(this string haystack, string needle, CompareOptions options) =>
            CultureInfo.InvariantCulture.CompareInfo.IndexOf(haystack, needle, options) >= 0;

        public static bool IsLower(this string str) => str == str.ToLowerInvariant();
        public static bool IsNumeric(this string str) => str.Length > 0 && str.All(char.IsDigit);
        public static bool IsAlphaNumeric(this string str) => str.All(char.IsLetterOrDigit);
        public static bool StartsWithAny(this string str, string[] values) => values.Any(str.StartsWith);

        public static string ToPrintable(this string str, int maxLength = int.MaxValue)
        {
            var s = new string(str.Where(c => !char.IsControl(c)).ToArray());
            return s.Length > maxLength ? s[..maxLength] : s;
        }
    }
}
