//! `ResourceDepositManager.ResourceDeposit`: one per 20 m cell, drawn from the cell's seed on first
//! use; static quarries' fixed tables (`MiningQuarry.UpdateStaticDeposit`).

use crate::rng::UnityRandom;

/// `ResourceDeposit.surveySpawnType`
pub const ITEM: i32 = 0;

/// `ResourceDepositEntry`
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub itemid: i32,
    pub efficiency: f32,
    pub amount: i32,
    pub start_amount: i32,
    pub work_needed: f32,
    pub work_done: f32,
    pub spawn_type: i32,
    pub liquid: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Deposit {
    pub origin: [f32; 3],
    pub last_survey_time: f32,
    pub entries: Vec<Entry>,
}

impl Default for Deposit {
    fn default() -> Self {
        Self { origin: [0.0; 3], last_survey_time: f32::NEG_INFINITY, entries: Vec::new() }
    }
}

impl Deposit {
    /// port: ResourceDepositManager.ResourceDeposit.Add
    pub fn add(&mut self, itemid: Option<i32>, amount: i32, work_needed: f32, liquid: bool) {
        // FindItemDefinition of a missing shortname is null in vanilla; no such item ships.
        let Some(itemid) = itemid else { return };
        self.entries.push(Entry { itemid, efficiency: 1.0, amount, start_amount: amount, work_needed, work_done: 0.0, spawn_type: ITEM, liquid });
    }
}

/// What a deposit's generation reads of the world.
pub trait DepositEnv {
    /// `World.Procedural`
    fn procedural(&self) -> bool;
    /// `TerrainMeta.BiomeMap.GetBiome(pos, mask)`
    fn biome(&self, x: f32, z: f32, mask: i32) -> f32;
    /// `TerrainMeta.TopologyMap.GetTopology(pos, mask)`
    fn topology(&self, x: f32, z: f32, mask: i32) -> bool;
    /// `ItemManager.FindItemDefinition(shortname).itemid`
    fn item(&self, shortname: &str) -> Option<i32>;
}

/// port: ResourceDepositManager.GetIndexFrom — truncating casts and division, so cell 0 spans ±20 m.
pub fn index_from(x: f32, z: f32) -> (i32, i32) {
    (rsf_unity::cast::f32_i32(x) / 20, rsf_unity::cast::f32_i32(z) / 20)
}

/// `(int)new Vector2(ix, iz).Seed(World.Seed + World.Salt)`.
pub fn cell_seed(cell: (i32, i32), world_seed: u32, salt: u32) -> i32 {
    let v = cell.0 as f32 * 10.0 + cell.1 as f32 * 100.0;
    world_seed.wrapping_add(salt).wrapping_add(rsf_unity::cast::f32_u32(v)) as i32
}

/// port: ResourceDepositManager.CreateFromPosition — the cell's deposit (the caller files it under
/// [`index_from`]; vanilla's own `Random.state` is saved and restored around the draws).
pub fn create_from_position(env: &dyn DepositEnv, pos: [f32; 3], world_seed: u32, salt: u32) -> Deposit {
    let cell = index_from(pos[0], pos[2]);
    let mut r = UnityRandom::init_state(cell_seed(cell, world_seed, salt));
    let mut d = Deposit { origin: [(cell.0 * 20) as f32, 0.0, (cell.1 * 20) as f32], ..Deposit::default() };
    let (x, z) = (pos[0], pos[2]);
    let biome = |mask| if env.biome(x, z, mask) > 0.5 { 1.0 } else { 0.0 };
    if r.range(0.0, 1.0) < 0.5 {
        d.add(env.item("stones"), 100, 1.0, false);
        return d;
    }
    let oil = if env.procedural() { 0.25 * biome(1) } else { 0.15 };
    if r.range(0.0, 1.0) >= 1.0 - oil {
        let amount = r.range_int(5000, 10000);
        d.add(env.item("crude.oil"), amount, r.range(8.0, 10.0), true);
        return d;
    }
    let amount = r.range_int(30000, 100000);
    d.add(env.item("stones"), amount, r.range(0.3, 0.5), false);
    let metal = if env.procedural() { biome(2) * 0.25 } else { 0.1 };
    if r.range(0.0, 1.0) >= 1.0 - metal {
        let amount = r.range_int(10000, 100000);
        d.add(env.item("metal.ore"), amount, r.range(2.0, 4.0), false);
    }
    let topo = |mask| if env.topology(x, z, mask) { 1.0 } else { 0.0 };
    let sulfur = if env.procedural() { biome(1) * (0.25 + 0.25 * topo(8) + 0.25 * topo(1)) } else { 0.1 };
    if r.range(0.0, 1.0) >= 1.0 - sulfur {
        let amount = r.range_int(10000, 100000);
        d.add(env.item("sulfur.ore"), amount, r.range(4.0, 4.0), false);
    }
    let hqm = if !env.procedural() {
        0.15
    } else if env.biome(x, z, 8) > 0.5 || env.biome(x, z, 4) > 0.5 {
        0.25
    } else {
        0.0
    };
    if r.range(0.0, 1.0) >= 1.0 - hqm {
        let amount = r.range_int(5000, 10000);
        d.add(env.item("hq.metal.ore"), amount, r.range(30.0, 50.0), false);
    }
    d
}

/// port: MiningQuarry.UpdateStaticDeposit — the fixed table of a `QuarryType`, then the liquids.
pub fn static_deposit(item: &dyn Fn(&str) -> Option<i32>, static_type: i32) -> Deposit {
    let solids: &[(&str, f32)] = match static_type {
        0 => &[("stones", 0.3), ("metal.ore", 5.0), ("sulfur.ore", 7.5), ("hq.metal.ore", 75.0)],
        1 => &[("metal.ore", 1.0), ("stones", 0.2)],
        2 => &[("sulfur.ore", 1.0)],
        3 => &[("hq.metal.ore", 20.0)],
        _ => &[],
    };
    let mut d = Deposit::default();
    for &(name, work) in solids {
        d.add(item(name), 1000, work, false);
    }
    d.add(item("crude.oil"), 1000, 16.666666, true);
    d.add(item("lowgradefuel"), 1000, 5.882353, true);
    d
}
