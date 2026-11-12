namespace Modscan;

public sealed record CurvePoint(double Share, int Plugins, int Items);
public sealed record Curve(string Name, int TotalItems, List<CurvePoint> Points, List<string> Order);

/// Greedy set-union curve: repeatedly admit the plugin that needs the fewest items not yet implemented.
/// A plugin is covered only when every item it uses is implemented.
public static class Coverage
{
    static readonly double[] Shares = [0.5, 0.8, 0.95, 1.0];

    public static Curve Build(string name, IReadOnlyList<(string Plugin, HashSet<string> Items)> plugins)
    {
        var covered = new HashSet<string>(StringComparer.Ordinal);
        var left = plugins.ToList();
        var order = new List<string>();
        var sizes = new List<int>();
        while (left.Count > 0)
        {
            var next = left.OrderBy(p => p.Items.Count(i => !covered.Contains(i))).ThenBy(p => p.Items.Count).ThenBy(p => p.Plugin).First();
            left.Remove(next);
            covered.UnionWith(next.Items);
            order.Add(next.Plugin);
            sizes.Add(covered.Count);
        }
        var points = Shares.Select(s =>
        {
            int n = Math.Max(1, (int)Math.Ceiling(s * plugins.Count));
            return new CurvePoint(s, n, sizes.Count >= n ? sizes[n - 1] : 0);
        }).ToList();
        return new Curve(name, covered.Count, points, order);
    }
}
