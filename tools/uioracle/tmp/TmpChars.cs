using System.Globalization;

/// The `char` tables TMP's layout runs on in this process (general category, ToUpper, ToLower), so the
/// port classifies as the oracle does. Layout: u16 n, n x (u16 first, u8 category) runs; then for
/// upper and for lower: u16 n, n x (u16 from, u16 to). Little-endian.
static class TmpChars
{
    public static int Run(Args args)
    {
        using var o = new BinaryWriter(File.Create(args.Positional(0)));
        var runs = new List<(ushort, byte)>();
        for (int c = 0; c <= char.MaxValue; c++)
        {
            byte category = (byte)char.GetUnicodeCategory((char)c);
            if (runs.Count == 0 || runs[^1].Item2 != category) runs.Add(((ushort)c, category));
        }
        o.Write((ushort)runs.Count);
        foreach (var (first, category) in runs) { o.Write(first); o.Write(category); }
        Map(o, char.ToUpper);
        Map(o, char.ToLower);
        Console.WriteLine($"tmporacle: {runs.Count} category runs, culture '{CultureInfo.CurrentCulture.Name}'");
        return 0;
    }

    static void Map(BinaryWriter o, Func<char, char> f)
    {
        var pairs = Enumerable.Range(0, char.MaxValue + 1).Where(c => f((char)c) != c).ToList();
        o.Write((ushort)pairs.Count);
        foreach (int c in pairs) { o.Write((ushort)c); o.Write((ushort)f((char)c)); }
    }
}
