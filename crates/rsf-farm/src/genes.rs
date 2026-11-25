//! `GrowableGenes` / `GrowableGene` / `GrowableGeneEncoding`: six slots of a `GeneType` and the
//! previous type (what crossbreeding replaced).

use crate::props::GeneWeight;
use crate::rng::Rand;
use crate::trace::mark;

pub const EMPTY: i32 = 0;
pub const WATER_REQUIREMENT: i32 = 1;
pub const GROWTH_SPEED: i32 = 2;
pub const YIELD: i32 = 3;
pub const HARDINESS: i32 = 4;
pub const SLOTS: usize = 6;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gene {
    /// port: GrowableGene.get_Type
    pub ty: i32,
    /// port: GrowableGene.get_PreviousType
    pub previous: i32,
}

impl Gene {
    /// port: GrowableGene.Set
    pub fn set(&mut self, ty: i32, first_set: bool) {
        mark("GrowableGene.Set");
        self.previous = if first_set { ty } else { self.ty };
        self.ty = ty;
    }
}

/// port: GrowableGene.IsPositive(GeneType)
pub fn is_positive(ty: i32) -> bool {
    matches!(ty, GROWTH_SPEED | HARDINESS | YIELD)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Genes(pub [Gene; SLOTS]);

impl Genes {
    /// port: GrowableGenes.GetGeneTypeCount
    pub fn count(&self, ty: i32) -> i32 {
        mark("GrowableGenes.GetGeneTypeCount");
        self.0.iter().filter(|g| g.ty == ty).count() as i32
    }

    /// port: GrowableGenes.GetPositiveGeneCount
    pub fn positive(&self) -> i32 {
        self.0.iter().filter(|g| is_positive(g.ty)).count() as i32
    }

    /// port: GrowableGenes.GetNegativeGeneCount
    pub fn negative(&self) -> i32 {
        SLOTS as i32 - self.positive()
    }

    /// port: GrowableGeneEncoding.EncodeGenesToInt
    pub fn encode(&self) -> i32 {
        mark("GrowableGeneEncoding.EncodeGenesToInt");
        self.0.iter().enumerate().fold(0, |n, (i, g)| set_bits(n, i, g.ty))
    }

    /// port: GrowableGeneEncoding.EncodePreviousGenesToInt
    pub fn encode_previous(&self) -> i32 {
        mark("GrowableGeneEncoding.EncodePreviousGenesToInt");
        self.0.iter().enumerate().fold(0, |n, (i, g)| set_bits(n, i, g.previous))
    }

    /// port: GrowableGeneEncoding.DecodeIntToGenes — `Set(type)`: previous = the old type.
    pub fn decode(&mut self, data: i32) {
        for (i, g) in self.0.iter_mut().enumerate() {
            g.set(get_bits(data, i), false);
        }
    }

    /// port: GrowableGeneEncoding.DecodeIntToPreviousGenes
    pub fn decode_previous(&mut self, data: i32) {
        for (i, g) in self.0.iter_mut().enumerate() {
            g.previous = get_bits(data, i);
        }
    }

    /// port: GrowableGenes.GenerateRandom — one weighted draw per slot (`firstSet`).
    pub fn generate_random(&mut self, weights: &[GeneWeight; 5], rng: &mut Rand) {
        for (slot, g) in self.0.iter_mut().enumerate() {
            let w = slot_weights(weights, slot);
            g.set(pick_weighted(&w, rng), true);
        }
    }

    /// port: GrowableGenes.GenerateFavourableGenes
    pub fn generate_favourable(&mut self, weights: &[GeneWeight; 5], chance: f32, rng: &mut Rand) {
        for (slot, g) in self.0.iter_mut().enumerate() {
            let w = slot_weights(weights, slot);
            g.set(pick_favourable(&w, chance, rng), true);
        }
    }
}

/// port: GrowableGeneEncoding.Set
fn set_bits(storage: i32, slot: usize, value: i32) -> i32 {
    mark("GrowableGeneEncoding.Set");
    let shift = slot as i32 * 5;
    (storage & !(31 << shift)) | (value << shift)
}

/// port: GrowableGeneEncoding.Get
fn get_bits(storage: i32, slot: usize) -> i32 {
    let shift = slot as i32 * 5;
    (storage & (31 << shift)) >> shift
}

/// port: GrowableGenes.CalculateBaseWeights
/// port: GrowableGenes.CalculateSlotWeights
/// — `baseWeights`/`slotWeights`
/// are six-long statics of which the five gene types fill the first five; the sixth stays
/// (weight 0, type Empty) and never wins a pick.
fn slot_weights(weights: &[GeneWeight; 5], slot: usize) -> [(f32, i32); 6] {
    mark("GrowableGenes.CalculateBaseWeights");
    mark("GrowableGenes.CalculateSlotWeights");
    let mut w = [(0.0, EMPTY); 6];
    for (t, gw) in weights.iter().enumerate() {
        w[t] = (gw.base + gw.slots[slot], t as i32);
    }
    w
}

/// port: GrowableGenes.PickWeightedGeneType
fn pick_weighted(w: &[(f32, i32); 6], rng: &mut Rand) -> i32 {
    mark("GrowableGenes.PickWeightedGeneType");
    let total = w.iter().fold(0.0f32, |a, x| a + x.0);
    let pick = rng.range("GrowableGenes.PickWeightedGeneType", 0.0, total);
    let mut acc = 0.0f32;
    for &(weight, ty) in w {
        acc += weight;
        if pick < acc {
            return ty;
        }
    }
    EMPTY
}

/// port: GrowableGenes.PickFavourableGeneType (`chance` < 0: PlanterBoxStatic.FavourableGeneChance,
/// resolved by the caller)
fn pick_favourable(w: &[(f32, i32); 6], chance: f32, rng: &mut Rand) -> i32 {
    let (pos, neg): (Vec<_>, Vec<_>) = w.iter().copied().partition(|x| is_positive(x.1));
    let sum_pos = pos.iter().fold(0.0f32, |a, x| a + x.0);
    let sum_neg = neg.iter().fold(0.0f32, |a, x| a + x.0);
    let scale = remap_clamped(chance.clamp(0.0, 1.0), 0.0, 1.0, 1.0, 0.0);
    let pick = rng.range("GrowableGenes.PickFavourableGeneType", 0.0, (f64::from(sum_pos) + f64::from(sum_neg) * f64::from(scale)) as f32);
    let mut acc = 0.0f32;
    for (weight, ty) in pos {
        acc += weight;
        if pick < acc {
            return ty;
        }
    }
    for (weight, ty) in neg {
        acc += weight * scale;
        if pick < acc {
            return ty;
        }
    }
    EMPTY
}

/// port: Mathx.RemapValClamped (`a != b` here)
fn remap_clamped(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    let t = ((f64::from(v) - f64::from(a)) / (f64::from(b) - f64::from(a))) as f32;
    let t = t.clamp(0.0, 1.0);
    (f64::from(c) + (f64::from(d) - f64::from(c)) * f64::from(t)) as f32
}
