//! `LivestockGenome`: two 2-bit alleles per gene (0 = unrolled, read as Ok; else allele + 1) at
//! `gene * 4 + copy * 2`, lineage markers at bits 20 and 24.

use super::{Convars, Gene};
use crate::rng::Draws;

/// `LivestockAllele`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Allele {
    Bad,
    Ok,
    Good,
}

impl Allele {
    fn from_i32(v: i32) -> Self {
        match v {
            0 => Self::Bad,
            2 => Self::Good,
            _ => Self::Ok,
        }
    }
}

/// `LivestockGenome.AllGenes`.
pub const ALL_GENES: [Gene; 5] = [Gene::Dung, Gene::Longevity, Gene::Yield, Gene::Fertility, Gene::Hardiness];

/// port: Rust.Ai.Gen2.LivestockGenome.IsRolled
pub fn is_rolled(genome: i32) -> bool {
    genome != 0
}

/// port: Rust.Ai.Gen2.LivestockGenome.ShiftFor
fn shift_for(gene: Gene, copy: i32) -> i32 {
    gene as i32 * 4 + copy * 2
}

/// port: Rust.Ai.Gen2.LivestockGenome.GetAllele
pub fn get_allele(genome: i32, gene: Gene, copy: i32) -> Allele {
    let n = (genome >> shift_for(gene, copy)) & 3;
    if n != 0 { Allele::from_i32(n - 1) } else { Allele::Ok }
}

/// port: Rust.Ai.Gen2.LivestockGenome.Expressed
pub fn expressed(genome: i32, gene: Gene) -> Allele {
    let (a, b) = (get_allele(genome, gene, 0), get_allele(genome, gene, 1));
    if a < b { b } else { a }
}

/// port: Rust.Ai.Gen2.LivestockGenome.IsPurebred
pub fn is_purebred(genome: i32, gene: Gene) -> bool {
    get_allele(genome, gene, 0) == get_allele(genome, gene, 1)
}

/// port: Rust.Ai.Gen2.LivestockGenome.Carried
pub fn carried(genome: i32, gene: Gene) -> Allele {
    let (a, b) = (get_allele(genome, gene, 0), get_allele(genome, gene, 1));
    if a > b { b } else { a }
}

/// port: Rust.Ai.Gen2.LivestockGenome.GetMarker
pub fn get_marker(genome: i32, copy: i32) -> i32 {
    (genome >> (20 + copy * 4)) & 0xF
}

/// port: Rust.Ai.Gen2.LivestockGenome.IsInbred
pub fn is_inbred(genome: i32) -> bool {
    is_rolled(genome) && get_marker(genome, 0) == get_marker(genome, 1)
}

/// port: Rust.Ai.Gen2.LivestockGenome.WithAllele
pub fn with_allele(genome: i32, gene: Gene, copy: i32, allele: Allele) -> i32 {
    let shift = shift_for(gene, copy);
    let bits = (allele as i32 + 1) & 3;
    (genome & !(3 << shift)) | (bits << shift)
}

/// port: Rust.Ai.Gen2.LivestockGenome.WithPair
pub fn with_pair(genome: i32, gene: Gene, first: Allele, second: Allele) -> i32 {
    with_allele(with_allele(genome, gene, 0, first), gene, 1, second)
}

/// port: Rust.Ai.Gen2.LivestockGenome.IsGodGenome
pub fn is_god_genome(genome: i32) -> bool {
    is_rolled(genome)
        && ALL_GENES.iter().all(|&g| get_allele(genome, g, 0) == Allele::Good && get_allele(genome, g, 1) == Allele::Good)
}

/// port: Rust.Ai.Gen2.LivestockGenome.WithMarkers
pub fn with_markers(genome: i32, first: i32, second: i32) -> i32 {
    (genome & -267_386_881) | ((first & 0xF) << 20) | ((second & 0xF) << 24)
}

/// port: Rust.Ai.Gen2.LivestockGenome.ExpressedQuality
pub fn expressed_quality(genome: i32) -> f32 {
    let sum: i32 = ALL_GENES.iter().map(|&g| expressed(genome, g) as i32).sum();
    (f64::from(sum as f32) / 10.0) as f32
}

/// port: Rust.Ai.Gen2.LivestockGenome.Combine
pub fn combine(rng: &mut impl Draws, cv: &Convars, mother: i32, father: i32, mutation_chance: f32) -> i32 {
    let mut genome = 0;
    for g in ALL_GENES {
        let a = inherited_allele(rng, mother, g);
        let b = inherited_allele(rng, father, g);
        genome = with_pair(genome, g, a, b);
    }
    let (m, f) = (inherited_marker(rng, mother), inherited_marker(rng, father));
    genome = with_markers(genome, m, f);
    mutate(rng, cv, genome, mutation_chance)
}

/// port: Rust.Ai.Gen2.LivestockGenome.InheritedAllele
fn inherited_allele(rng: &mut impl Draws, parent: i32, gene: Gene) -> Allele {
    get_allele(parent, gene, coin_flip(rng))
}

/// port: Rust.Ai.Gen2.LivestockGenome.InheritedMarker
fn inherited_marker(rng: &mut impl Draws, parent: i32) -> i32 {
    get_marker(parent, coin_flip(rng))
}

/// port: Rust.Ai.Gen2.LivestockGenome.CoinFlip
fn coin_flip(rng: &mut impl Draws) -> i32 {
    if rng.draw_value("LivestockGenome.CoinFlip") < 0.5 { 0 } else { 1 }
}

/// port: Rust.Ai.Gen2.LivestockGenome.Mutate
pub fn mutate(rng: &mut impl Draws, cv: &Convars, mut genome: i32, chance: f32) -> i32 {
    if chance <= 0.0 {
        return genome;
    }
    for g in ALL_GENES {
        for copy in 0..2 {
            if rng.draw_value("LivestockGenome.Mutate") < chance {
                genome = with_allele(genome, g, copy, roll_allele(rng, cv));
            }
        }
    }
    genome
}

/// port: Rust.Ai.Gen2.LivestockGenome.RollAllele
pub fn roll_allele(rng: &mut impl Draws, cv: &Convars) -> Allele {
    let good = crate::math::clamp01(cv.gene_good_chance);
    let bad = crate::math::clamp01(cv.gene_bad_chance);
    let v = rng.draw_value("LivestockGenome.RollAllele");
    if v < good {
        return Allele::Good;
    }
    if f64::from(v) > 1.0 - f64::from(bad) {
        return Allele::Bad;
    }
    Allele::Ok
}

/// port: Rust.Ai.Gen2.LivestockGenome.RollMarker
pub fn roll_marker(rng: &mut impl Draws) -> i32 {
    rng.draw_int("LivestockGenome.RollMarker", 0, 16)
}

/// port: Rust.Ai.Gen2.LivestockGenome.Roll
pub fn roll(rng: &mut impl Draws, cv: &Convars) -> i32 {
    let mut genome = 0;
    for g in ALL_GENES {
        let a = roll_allele(rng, cv);
        let b = roll_allele(rng, cv);
        genome = with_pair(genome, g, a, b);
    }
    let (m, f) = (roll_marker(rng), roll_marker(rng));
    with_markers(genome, m, f)
}

/// port: Rust.Ai.Gen2.LivestockGeneRange.TraitFor
pub fn trait_for(genome: i32, gene: Gene, cv: &Convars) -> f32 {
    let t = (f64::from(expressed(genome, gene) as i32 as f32) / 2.0) as f32;
    if is_inbred(genome) { (f64::from(t) * f64::from(crate::math::clamp01(cv.inbred_scale))) as f32 } else { t }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.BadScaleFor
fn bad_scale_for(gene: Gene, cv: &Convars) -> f32 {
    match gene {
        Gene::Dung => cv.gene_dung_bad,
        Gene::Longevity => cv.gene_longevity_bad,
        Gene::Yield => cv.gene_yield_bad,
        Gene::Fertility => cv.gene_fertility_bad,
        Gene::Hardiness => cv.gene_hardiness_bad,
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.GoodScaleFor
pub fn good_scale_for(gene: Gene, cv: &Convars) -> f32 {
    match gene {
        Gene::Dung => cv.gene_dung_good,
        Gene::Longevity => cv.gene_longevity_good,
        Gene::Yield => cv.gene_yield_good,
        Gene::Fertility => cv.gene_fertility_good,
        Gene::Hardiness => cv.gene_hardiness_good,
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.GeneScaleOf
pub fn gene_scale_of(genome: i32, gene: Gene, cv: &Convars) -> f32 {
    let t = trait_for(genome, gene, cv);
    let b = if t < 0.5 {
        crate::math::lerp(bad_scale_for(gene, cv), 1.0, (f64::from(t) * 2.0) as f32)
    } else {
        crate::math::lerp(1.0, good_scale_for(gene, cv), (f64::from(t) * 2.0 - 1.0) as f32)
    };
    0.01f32.max(b)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.GeneScale
pub fn gene_scale(genome: i32, gene: Gene, cv: &Convars) -> f32 {
    if !cv.genes_enabled {
        return 1.0;
    }
    gene_scale_of(genome, gene, cv)
}
