//! `LivestockGenome` (the `Genes` sync var, `livestock::sync`): two 2-bit alleles per gene
//! (0 = unrolled Ok, else allele + 1), lineage markers at bit 20 and 24.

use rsf_ai::livestock::Convars;

use crate::math::mathf::{clamp01, lerp_exact};

/// `LivestockGene`, in genome order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gene {
    Dung,
    Longevity,
    Yield,
    Fertility,
    Hardiness,
}

pub const ALL: [Gene; 5] = [Gene::Dung, Gene::Longevity, Gene::Yield, Gene::Fertility, Gene::Hardiness];

/// port: LivestockGenome.GetAllele — Bad 0, Ok 1, Good 2.
#[crate::probe::hit]
fn allele(genome: i32, gene: Gene, copy: i32) -> i32 {
    match (genome >> (gene as i32 * 4 + copy * 2)) & 3 {
        0 => 1,
        n => n - 1,
    }
}

/// port: LivestockGenome.IsInbred — rolled, with equal lineage markers.
#[crate::probe::hit]
fn is_inbred(genome: i32) -> bool {
    genome != 0 && (genome >> 20) & 0xF == (genome >> 24) & 0xF
}

/// port: LivestockGeneRange.TraitFor — the expressed (better) allele over 2.
#[crate::probe::hit]
fn trait_for(genome: i32, gene: Gene, cv: &Convars) -> f32 {
    let t = allele(genome, gene, 0).max(allele(genome, gene, 1)) as f32 / 2.0;
    if is_inbred(genome) { t * clamp01(cv.inbred_scale) } else { t }
}

/// `Livestock.gene<X>Bad` / `gene<X>Good`.
fn bad_good(gene: Gene, cv: &Convars) -> (f32, f32) {
    match gene {
        Gene::Dung => (cv.gene_dung_bad, cv.gene_dung_good),
        Gene::Longevity => (cv.gene_longevity_bad, cv.gene_longevity_good),
        Gene::Yield => (cv.gene_yield_bad, cv.gene_yield_good),
        Gene::Fertility => (cv.gene_fertility_bad, cv.gene_fertility_good),
        Gene::Hardiness => (cv.gene_hardiness_bad, cv.gene_hardiness_good),
    }
}

/// `Livestock.gene<X>Good`.
pub fn good(gene: Gene, cv: &Convars) -> f32 {
    bad_good(gene, cv).1
}

/// port: Rust.Ai.Gen2.LivestockAnimal.GeneScaleOf — 1 without `genesEnabled` (`GeneScale`).
#[crate::probe::hit]
pub fn scale(genome: i32, gene: Gene, cv: &Convars) -> f32 {
    if !cv.genes_enabled {
        return 1.0;
    }
    let t = trait_for(genome, gene, cv);
    let (bad, good) = bad_good(gene, cv);
    let s = if t < 0.5 { lerp_exact(bad, 1.0, t * 2.0) } else { lerp_exact(1.0, good, t * 2.0 - 1.0) };
    s.max(0.01)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.GeneSaleScale — the mean gene scale, weighted by `priceGeneWeight`.
#[crate::probe::hit]
pub fn sale_scale(genome: i32, cv: &Convars) -> f32 {
    let mut sum = 0.0f32;
    for g in ALL {
        sum += scale(genome, g, cv);
    }
    (1.0 + (f64::from(sum / 5.0) - 1.0) * f64::from(cv.price_gene_weight)).max(0.0) as f32
}
