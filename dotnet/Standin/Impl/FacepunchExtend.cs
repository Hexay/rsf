using System;
using System.Linq;
using Rsf.Standin;

namespace Facepunch.Extend
{
    public static partial class StringExtensions
    {
        public static string[] SplitQuotesStrings(this string input, int maxCount = int.MaxValue) =>
            Words.Split(input ?? "").Take(maxCount).ToArray();

        public static StringView[] SplitQuotesStrings(this StringView input, int maxCount = int.MaxValue) =>
            Array.ConvertAll(SplitQuotesStrings(input.ToString(), maxCount), s => (StringView)s);

        public static string QuoteSafe(this string str) => "\"" + (str ?? "").Replace("\"", "\\\"").TrimEnd('\\') + "\"";

        public static bool Contains(this string source, string toCheck, StringComparison comp) =>
            source?.IndexOf(toCheck, comp) >= 0;
    }
}
