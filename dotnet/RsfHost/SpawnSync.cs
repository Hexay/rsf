using System.Text.Json;
using Rsf.Standin;

namespace RsfHost;

/// `SpawnHandler.Instance`'s AllSpawnPopulations / SpawnDistributions from the server
/// (crates/rsf-server/src/populate/plugin.rs): read at boot and once a second, one proxy per
/// population kept. Plugins' field edits go back after each managed call as `set` commands.
static class SpawnSync
{
    record struct Fields(float TargetDensity, float SpawnRate, int ClusterSizeMin, int ClusterSizeMax, bool ScaleWithLargeMaps,
        bool ScaleWithSpawnFilter, bool ScaleWithServerPopulation, bool EnforcePopulationLimits, bool AlignToNormal);

    static DensitySpawnPopulation[] pops = [];
    static Fields[] sent = [];
    static double next;

    // Pending field edits go first: EnforceLimits right after an edit must see it.
    public static void Boot() => RsfWorld.SpawnCommand = c => { Flush(); Host.SpawnCommand(c); };

    public static void Refresh(double now)
    {
        if (now < next) return;
        next = now + 1;
        Read();
    }

    public static void Read()
    {
        var json = Host.SpawnPopulations();
        if (json.Length == 0 || SingletonComponent<SpawnHandler>.Instance is not { } h) return;
        using var doc = JsonDocument.Parse(json);
        var all = doc.RootElement.EnumerateArray().ToArray();
        if (pops.Length != all.Length)
        {
            pops = all.Select(Create).ToArray();
            h.AllSpawnPopulations = pops.Cast<SpawnPopulationBase>().ToArray();
            h.SpawnPopulations = h.AllSpawnPopulations;
            h.SpawnDistributions = pops.Select(_ => new SpawnDistribution(default(Chain))).ToArray();
            sent = new Fields[pops.Length];
        }
        for (var i = 0; i < all.Length; i++)
        {
            var (p, e, d) = (pops[i], all[i], h.SpawnDistributions[i]);
            d.Count = e.GetProperty("count").GetInt32();
            d.Density = e.GetProperty("density").GetSingle();
            d.rsfTarget = e.GetProperty("target").GetInt32();
            p._targetDensity = e.GetProperty("targetDensity").GetSingle();
            p.SpawnRate = e.GetProperty("spawnRate").GetSingle();
            p.ClusterSizeMin = e.GetProperty("clusterSizeMin").GetInt32();
            p.ClusterSizeMax = e.GetProperty("clusterSizeMax").GetInt32();
            p.ScaleWithLargeMaps = e.GetProperty("scaleWithLargeMaps").GetBoolean();
            p.ScaleWithSpawnFilter = e.GetProperty("scaleWithSpawnFilter").GetBoolean();
            p.ScaleWithServerPopulation = e.GetProperty("scaleWithServerPopulation").GetBoolean();
            p.EnforcePopulationLimits = e.GetProperty("enforcePopulationLimits").GetBoolean();
            p.AlignToNormal = e.GetProperty("alignToNormal").GetBoolean();
            sent[i] = Of(p);
        }
    }

    static DensitySpawnPopulation Create(JsonElement e)
    {
        var convar = e.GetProperty("convar");
        var p = convar.ValueKind == JsonValueKind.String
            ? (DensitySpawnPopulation)Proxy.Create(typeof(ConvarControlledSpawnPopulation))
            : (DensitySpawnPopulation)Proxy.Create(typeof(DensitySpawnPopulation));
        if (p is ConvarControlledSpawnPopulation c) c.PopulationConvar = convar.GetString();
        p.name = e.GetProperty("name").GetString() ?? "";
        return p;
    }

    static Fields Of(DensitySpawnPopulation p) => new(p._targetDensity, p.SpawnRate, p.ClusterSizeMin, p.ClusterSizeMax,
        p.ScaleWithLargeMaps, p.ScaleWithSpawnFilter, p.ScaleWithServerPopulation, p.EnforcePopulationLimits, p.AlignToNormal);

    /// Changed populations as `set <index> <json>`, before any EnforceLimits/Fill queued after them.
    public static void Flush()
    {
        for (var i = 0; i < pops.Length; i++)
        {
            var now = Of(pops[i]);
            if (now == sent[i]) continue;
            sent[i] = now;
            var f = new Dictionary<string, object>
            {
                ["targetDensity"] = now.TargetDensity, ["spawnRate"] = now.SpawnRate,
                ["clusterSizeMin"] = now.ClusterSizeMin, ["clusterSizeMax"] = now.ClusterSizeMax,
                ["scaleWithLargeMaps"] = now.ScaleWithLargeMaps, ["scaleWithSpawnFilter"] = now.ScaleWithSpawnFilter,
                ["scaleWithServerPopulation"] = now.ScaleWithServerPopulation,
                ["enforcePopulationLimits"] = now.EnforcePopulationLimits, ["alignToNormal"] = now.AlignToNormal,
            };
            Host.SpawnCommand($"set {i} {JsonSerializer.Serialize(f)}");
        }
    }
}
