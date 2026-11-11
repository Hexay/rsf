//! `LivestockGenome` (the `Genes` sync var, `livestock::sync`): two 2-bit alleles per gene
//! (0 = unrolled Ok, else allele + 1), lineage markers at bit 20 and 24.

use crate::math::mathf::lerp_exact;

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

/// `Livestock.inbredScale`.
const INBRED_SCALE: f32 = 0.5;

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
fn trait_for(genome: i32, gene: Gene) -> f32 {
    let t = allele(genome, gene, 0).max(allele(genome, gene, 1)) as f32 / 2.0;
    if is_inbred(genome) { t * INBRED_SCALE } else { t }
}

/// `Livestock.gene<X>Bad` / `gene<X>Good`.
fn bad_good(gene: Gene) -> (f32, f32) {
    match gene {
        Gene::Dung => (0.6, 1.6),
        Gene::Longevity => (0.65, 1.5),
        Gene::Yield => (0.6, 1.6),
        Gene::Fertility => (0.65, 1.6),
        Gene::Hardiness => (0.7, 1.5),
    }
}

/// `Livestock.geneYieldGood`.
pub fn good(gene: Gene) -> f32 {
    bad_good(gene).1
}

/// port: LivestockAnimal.GeneScaleOf (`genesEnabled` defaults on).
#[crate::probe::hit]
pub fn scale(genome: i32, gene: Gene) -> f32 {
    let t = trait_for(genome, gene);
    let (bad, good) = bad_good(gene);
    let s = if t < 0.5 { lerp_exact(bad, 1.0, t * 2.0) } else { lerp_exact(1.0, good, t * 2.0 - 1.0) };
    s.max(0.01)
}

/// port: LivestockAnimal.GeneSaleScale — the mean gene scale, `priceGeneWeight` 1.
#[crate::probe::hit]
pub fn sale_scale(genome: i32) -> f32 {
    let mut sum = 0.0f32;
    for g in ALL {
        sum += scale(genome, g);
    }
    (1.0 + (f64::from(sum / 5.0) - 1.0)).max(0.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calfs_genes_give_their_sale_average() {
        // hunt-10 s7 calfmale 33309 ("Sherman", livestock::sync's test).
        assert!((sale_scale(0x041A_D659) - 1.05).abs() < 1e-6, "vanilla's payload: sale 0.1575 = 1.05 × the wild 0.15");
    }
}
